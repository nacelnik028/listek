//! Poznámky jako obyčejné soubory `.txt` v jedné složce. Zvýraznění leží vedle
//! v podsložce, takže samotný text zůstává čistý.

use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use chrono::{Local, NaiveDateTime};

use crate::marks::{self, Anchored, Mark};
use crate::sync::fingerprint;
use crate::text::is_blank;

const TRASH: &str = "Koš";
const MARKS: &str = ".zvyrazneni";
const ID_FORMAT: &str = "%Y-%m-%d %H.%M.%S";
const ID_LEN: usize = "2027-01-01 12.00.00".len();
/// Větší soubory sem někdo odložil omylem, poznámky to nejsou.
pub const MAX_SIZE: u64 = 5 * 1024 * 1024;

/// Do složky zapisuje okno i spojení s mobilem, každé ve svém vlákně.
static WRITING: Mutex<()> = Mutex::new(());

fn writing() -> MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

type Stamp = (SystemTime, u64);

#[derive(Debug, Clone)]
pub struct Note {
    /// Název souboru, např. `2027-01-01 12.00.00.txt`.
    pub id: String,
    pub text: String,
    pub marks: Vec<Mark>,
    pub modified: SystemTime,
    size: u64,
    marks_stamp: Option<Stamp>,
}

#[derive(Debug, PartialEq)]
pub enum Saved {
    /// Na disku už přesně tohle je, nebo není co ukládat.
    Unchanged,
    Written,
    /// Soubor mezitím změnil někdo jiný, náš text je v nové poznámce.
    Conflict { new_id: String },
}

/// Stačí k vrácení smazané poznámky.
#[derive(Debug, Clone)]
pub struct Trashed {
    pub id: String,
    path: PathBuf,
}

pub struct Store {
    dir: PathBuf,
    /// Od naposledy změněné.
    notes: Vec<Note>,
}

impl Store {
    pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        let mut store = Self { dir, notes: Vec::new() };
        store.refresh()?;
        Ok(store)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    /// Volný název souboru podle času založení. Nesmí se krýt ani s ničím v koši,
    /// jinak by se vrácený lístek popral s nově založeným.
    pub fn new_id(&self, now: NaiveDateTime) -> String {
        free_name(&[&self.dir, &self.dir.join(TRASH)], &format!("{}.txt", now.format(ID_FORMAT)))
    }

    /// Čas založení zapsaný v názvu souboru.
    pub fn created(id: &str) -> Option<NaiveDateTime> {
        NaiveDateTime::parse_from_str(id.get(..ID_LEN)?, ID_FORMAT).ok()
    }

    /// Prázdný text se nikdy nezapíše, aby nepřepsal poslední obsah.
    pub fn save(&mut self, id: &str, text: &str, marks: &[Mark]) -> io::Result<Saved> {
        if is_blank(text) {
            return Ok(Saved::Unchanged);
        }
        let _guard = writing();
        let known = self.get(id);
        let same_text = known.is_some_and(|n| n.text == text);
        if same_text && known.is_some_and(|n| n.marks == marks) {
            return Ok(Saved::Unchanged);
        }
        let path = self.dir.join(id);
        if let Ok(meta) = fs::metadata(&path) {
            let ours = known.is_some_and(|n| {
                stamp(&meta) == (n.modified, n.size) || read_text(&path).as_ref() == Some(&n.text)
            });
            if !ours {
                let new_id = self.new_id(Local::now().naive_local());
                self.write(&new_id, text, marks, true)?;
                self.reload()?;
                return Ok(Saved::Conflict { new_id });
            }
        }
        let missing = !path.exists();
        self.write(id, text, marks, !same_text || missing)?;
        Ok(Saved::Written)
    }

    /// Podoba lístku z mobilu. `false`: na disku je něco jiného, než z čeho mobil vyšel.
    pub fn accept(
        &mut self,
        id: &str,
        text: &str,
        marks: &[Mark],
        modified: SystemTime,
        expect: Option<&str>,
    ) -> io::Result<bool> {
        let _guard = writing();
        self.reload()?;
        let known = self.get(id).map(|n| fingerprint(&n.text, &n.marks));
        let path = self.dir.join(id);
        if known.as_deref() != expect || (known.is_none() && path.exists()) {
            return Ok(false);
        }
        self.write(id, text, marks, true)?;
        File::options().write(true).open(&path)?.set_modified(modified)?;
        self.reload()?;
        Ok(true)
    }

    /// Smazání z mobilu, za stejné podmínky.
    pub fn discard(&mut self, id: &str, expect: &str) -> io::Result<bool> {
        let _guard = writing();
        self.reload()?;
        if self.get(id).is_none_or(|n| fingerprint(&n.text, &n.marks) != expect) {
            return Ok(false);
        }
        self.move_to_trash(id)?;
        Ok(true)
    }

    fn write(&mut self, id: &str, text: &str, marks: &[Mark], with_text: bool) -> io::Result<()> {
        let path = self.dir.join(id);
        if with_text {
            write_atomic(&path, text.as_bytes())?;
        }
        let marks_path = self.marks_path(id);
        if !marks.is_empty() {
            fs::create_dir_all(self.dir.join(MARKS))?;
            write_atomic(&marks_path, &serde_json::to_vec(&marks::anchor(marks, text))?)?;
        } else if marks_path.exists() {
            fs::remove_file(&marks_path)?;
        }
        let (modified, size) = stamp(&fs::metadata(&path)?);
        let marks_stamp = fs::metadata(&marks_path).ok().map(|m| stamp(&m));
        self.put(Note { id: id.into(), text: text.into(), marks: marks.into(), modified, size, marks_stamp });
        Ok(())
    }

    fn put(&mut self, note: Note) {
        self.notes.retain(|n| n.id != note.id);
        self.notes.push(note);
        self.sort();
    }

    fn sort(&mut self) {
        self.notes.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.id.cmp(&a.id)));
    }

    /// Přesune poznámku do podsložky Koš. Nic se nemaže natrvalo.
    pub fn trash(&mut self, id: &str) -> io::Result<Trashed> {
        let _guard = writing();
        self.move_to_trash(id)
    }

    fn move_to_trash(&mut self, id: &str) -> io::Result<Trashed> {
        let bin = self.dir.join(TRASH);
        fs::create_dir_all(&bin)?;
        let target = bin.join(free_name(&[&bin], id));
        let path = self.dir.join(id);
        if path.exists() {
            fs::rename(&path, &target)?;
        } else if let Some(note) = self.get(id) {
            write_atomic(&target, note.text.as_bytes())?;
        }
        self.notes.retain(|n| n.id != id);
        Ok(Trashed { id: id.into(), path: target })
    }

    pub fn restore(&mut self, trashed: &Trashed) -> io::Result<String> {
        let id = free_name(&[&self.dir], &trashed.id);
        fs::rename(&trashed.path, self.dir.join(&id))?;
        self.refresh()?;
        Ok(id)
    }

    /// Načte změny, které ve složce udělal někdo jiný.
    pub fn refresh(&mut self) -> io::Result<()> {
        // Text a zvýraznění jsou dva soubory, mezi jejich zápisem se číst nesmí.
        let _guard = writing();
        self.reload()
    }

    fn reload(&mut self) -> io::Result<()> {
        let mut known: HashMap<String, Note> =
            self.notes.drain(..).map(|n| (n.id.clone(), n)).collect();
        for entry in fs::read_dir(&self.dir)?.flatten() {
            let Ok(id) = entry.file_name().into_string() else { continue };
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() || !id.to_lowercase().ends_with(".txt") || meta.len() > MAX_SIZE {
                continue;
            }
            let (modified, size) = stamp(&meta);
            let marks_path = self.marks_path(&id);
            let marks_stamp = fs::metadata(&marks_path).ok().map(|m| stamp(&m));
            if let Some(note) = known.remove(&id)
                && (note.modified, note.size, note.marks_stamp) == (modified, size, marks_stamp)
            {
                self.notes.push(note);
                continue;
            }
            let Some(text) = read_text(&entry.path()).filter(|t| !is_blank(t)) else { continue };
            let marks = fs::read(&marks_path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Vec<Anchored>>(&b).ok())
                .map(|a| marks::resolve(&a, &text))
                .unwrap_or_default();
            self.notes.push(Note { id, text, marks, modified, size, marks_stamp });
        }
        self.sort();
        Ok(())
    }

    fn marks_path(&self, id: &str) -> PathBuf {
        self.dir.join(MARKS).join(format!("{id}.json"))
    }
}

fn stamp(meta: &Metadata) -> Stamp {
    (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len())
}

/// Jen UTF-8. Soubor v jiném kódování radši nečteme, než abychom ho při uložení poškodili.
fn read_text(path: &Path) -> Option<String> {
    let text = String::from_utf8(fs::read(path).ok()?).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// `název.txt`, případně `název (2).txt`, pokud je v některé ze složek obsazený.
fn free_name(dirs: &[&Path], name: &str) -> String {
    let free = |n: &String| dirs.iter().all(|d| !d.join(n).exists());
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "txt"));
    let numbered = (2..).map(|i| format!("{stem} ({i}).{ext}"));
    std::iter::once(name.to_owned()).chain(numbered).find(free).unwrap()
}

/// Zapíše bokem a přejmenuje, aby výpadek nenechal soubor napůl.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}
