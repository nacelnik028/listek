//! Předávání lístků mobilu. Co se má kam zkopírovat, rozhoduje mobil. Tady se jen hlídá,
//! aby nepřepsal nic, co ještě neviděl. Popis zpráv je v `mobil/SPOJENI.md`.

use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ring::digest::{Context, SHA256, digest};
use serde::{Deserialize, Serialize};

use crate::marks::Mark;
use crate::store::{MAX_SIZE, Store};
use crate::text::is_blank;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Ask {
    Hello { token: String, device: String },
    /// `known` je otisk seznamu, který už mobil má.
    List { known: Option<String> },
    Get { ids: Vec<String> },
    /// `expect` je otisk podoby, ze které mobil vyšel. `None`: lístek tu ještě být nemá.
    Put { id: String, text: String, marks: Vec<Mark>, modified: u64, expect: Option<String> },
    Delete { id: String, expect: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Answer {
    Welcome { computer: String },
    Same,
    /// Dvojice název a otisk.
    List { digest: String, notes: Vec<(String, String)> },
    Notes { notes: Vec<Full> },
    Done { hash: Option<String> },
    /// Lístek mezitím vypadá jinak, než mobil čekal.
    Changed,
    Refused { why: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Full {
    pub id: String,
    pub text: String,
    pub marks: Vec<Mark>,
    /// Milisekundy od roku 1970.
    pub modified: u64,
    pub hash: String,
}

pub struct Desk {
    store: Store,
}

impl Desk {
    pub fn open(dir: &Path) -> io::Result<Self> {
        Ok(Self { store: Store::open(dir)? })
    }

    /// Druhá hodnota říká, jestli se ve složce něco změnilo.
    pub fn answer(&mut self, ask: Ask) -> (Answer, bool) {
        match self.try_answer(ask) {
            Ok(Answer::Done { hash }) => (Answer::Done { hash }, true),
            Ok(answer) => (answer, false),
            Err(e) => (Answer::Refused { why: e.to_string() }, false),
        }
    }

    fn try_answer(&mut self, ask: Ask) -> io::Result<Answer> {
        Ok(match ask {
            // Přihlášení vyřídilo už spojení.
            Ask::Hello { .. } => Answer::Same,
            Ask::List { known } => {
                self.store.refresh()?;
                let notes: Vec<(String, String)> =
                    self.store.notes().iter().map(|n| (n.id.clone(), fingerprint(&n.text, &n.marks))).collect();
                let all: String = notes.iter().map(|(id, hash)| format!("{id}\n{hash}\n")).collect();
                let digest = hex(digest(&SHA256, all.as_bytes()).as_ref());
                if known.as_ref() == Some(&digest) { Answer::Same } else { Answer::List { digest, notes } }
            }
            Ask::Get { ids } => {
                self.store.refresh()?;
                let notes = ids.iter().filter_map(|id| self.store.get(id)).map(|n| Full {
                    id: n.id.clone(),
                    text: n.text.clone(),
                    marks: n.marks.clone(),
                    modified: n.modified.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
                    hash: fingerprint(&n.text, &n.marks),
                });
                Answer::Notes { notes: notes.collect() }
            }
            Ask::Put { id, text, marks, modified, expect } => {
                if !is_safe_name(&id) {
                    return Ok(refuse("Takhle se soubor ve Windows jmenovat nemůže."));
                }
                let length = text.chars().count();
                let marks_fit = marks.iter().all(|m| m.start < m.end && m.end <= length);
                if is_blank(&text) || text.contains('\r') || text.len() as u64 > MAX_SIZE || !marks_fit {
                    return Ok(refuse("Tenhle lístek nejde uložit."));
                }
                let modified = (UNIX_EPOCH + Duration::from_millis(modified)).min(SystemTime::now());
                if self.store.accept(&id, &text, &marks, modified, expect.as_deref())? {
                    Answer::Done { hash: Some(fingerprint(&text, &marks)) }
                } else {
                    Answer::Changed
                }
            }
            Ask::Delete { id, expect } => {
                if self.store.discard(&id, &expect)? { Answer::Done { hash: None } } else { Answer::Changed }
            }
        })
    }
}

fn refuse(why: &str) -> Answer {
    Answer::Refused { why: why.into() }
}

/// Otisk textu i se zvýrazněním. Počítá se stejně v mobilu.
pub fn fingerprint(text: &str, marks: &[Mark]) -> String {
    let mut lines: Vec<String> =
        marks.iter().map(|m| format!("{} {} {:?} {}\n", m.start, m.end, m.pen, m.seed)).collect();
    lines.sort();
    let mut all = Context::new(&SHA256);
    all.update(text.as_bytes());
    all.update(&[0]);
    all.update(lines.concat().as_bytes());
    hex(all.finish().as_ref())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Obyčejný název `.txt`, který nevede z naší složky ven a Windows pod ním nemají nic vlastního.
pub fn is_safe_name(id: &str) -> bool {
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    let low = id.to_lowercase();
    let Some(stem) = low.strip_suffix(".txt") else { return false };
    let first = stem.split('.').next().unwrap_or("").trim_end();
    let port = ["com", "lpt"].iter().any(|p| first.strip_prefix(p).is_some_and(|n| n.chars().count() == 1));
    let clean = |c: char| !c.is_control() && !"\\/:*?\"<>|".contains(c);
    !stem.trim().is_empty()
        && !stem.starts_with(['.', ' '])
        && id.encode_utf16().count() <= 200
        && id.chars().all(clean)
        && !DEVICES.contains(&first)
        && !port
}
