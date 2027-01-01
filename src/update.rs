//! Aktualizace z vydání na GitHubu. Novou verzi tam po každé změně sestaví
//! `.github/workflows/windows.yml`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ring::digest::{SHA256, digest};
use serde::Deserialize;
use ureq::tls::{RootCerts, TlsConfig};

use crate::link;
use crate::sync::hex;

pub const RELEASES: &str = "https://github.com/nacelnik028/listek/releases";

/// Hned po přihlášení do Windows ještě nebývá internet a stará kopie možná teprve končí.
const FIRST: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(60 * 60);
const AFTER_ERROR: Duration = Duration::from_secs(10 * 60);
/// Jak často připomínat staženou verzi, než se okno schová a půjde ji zapnout.
const REMIND: Duration = Duration::from_secs(30);

const MAX_SIZE: u64 = 100 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// Verzi mají jen sestavení z GitHubu. To místní by se jinak samo přepsalo starší podobou.
    pub fn built() -> Option<Self> {
        option_env!("LISTEK_VERZE")?.parse().ok()
    }
}

impl FromStr for Version {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("{text:?} není verze");
        let mut numbers = [0; 3];
        let mut parts = text.split('.');
        for number in &mut numbers {
            let part = parts.next().filter(|p| p.bytes().all(|b| b.is_ascii_digit())).ok_or_else(wrong)?;
            *number = part.parse().map_err(|_| wrong())?;
        }
        if parts.next().is_some() { Err(wrong()) } else { Ok(Self(numbers)) }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [major, minor, build] = self.0;
        write!(f, "{major}.{minor}.{build}")
    }
}

/// Jak dopadla poslední kontrola: nic nového, nainstalovaná novější verze, nebo chyba.
pub type Outcome = Result<Option<Version>, String>;

/// Řádek do Nastavení.
pub fn about(current: Option<Version>, last: &Outcome) -> String {
    let Some(current) = current else {
        return "Sestaveno na tomhle počítači, samo se neaktualizuje.".into();
    };
    match last {
        Ok(None) => format!("Verze {current}, aktualizuje se sama."),
        Ok(Some(new)) => format!("Verze {current}. Novější {new} se zapne, až okno schováš."),
        Err(problem) => format!("Verze {current}. Aktualizace se nepovedla: {problem}"),
    }
}

/// Soubor `verze.json` u každého vydání.
#[derive(Deserialize)]
struct Release {
    version: String,
    sha256: String,
}

/// Když vyšla novější verze, dá ji na místo `exe`. Poběží od příštího spuštění.
pub fn run(releases: &str, exe: &Path, current: Version) -> Outcome {
    let agent = agent(releases);
    let latest = download(&agent, &format!("{releases}/latest/download/verze.json"))?;
    let latest: Release = serde_json::from_slice(&latest).map_err(|e| e.to_string())?;
    let version: Version = latest.version.parse()?;
    if version <= current {
        return Ok(None);
    }
    let program = download(&agent, &format!("{releases}/download/v{version}/listek.exe"))?;
    if !hex(digest(&SHA256, &program).as_ref()).eq_ignore_ascii_case(&latest.sha256) {
        return Err("stažený soubor je poškozený".into());
    }
    replace(exe, &program).map_err(|e| e.to_string())?;
    Ok(Some(version))
}

fn agent(releases: &str) -> ureq::Agent {
    // Certifikáty posuzují Windows, takže nevadí ani antivirus, který spojení kontroluje.
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(link::provider())
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(releases.starts_with("https:"))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into()
}

fn download(agent: &ureq::Agent, address: &str) -> Result<Vec<u8>, String> {
    let mut answer = agent.get(address).call().map_err(|e| e.to_string())?;
    answer.body_mut().with_config().limit(MAX_SIZE).read_to_vec().map_err(|e| e.to_string())
}

fn beside(exe: &Path, what: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(what);
    name.into()
}

/// Běžící program Windows přepsat nedovolí, přejmenovat ano.
fn replace(exe: &Path, program: &[u8]) -> io::Result<()> {
    let (new, old) = (beside(exe, ".nova"), beside(exe, ".stara"));
    let swapped = fs::write(&new, program).and_then(|()| fs::rename(exe, &old)).and_then(|()| {
        fs::rename(&new, exe).inspect_err(|_| {
            let _ = fs::rename(&old, exe);
        })
    });
    if swapped.is_err() {
        let _ = fs::remove_file(&new);
    }
    swapped
}

/// Uklidí po minulé aktualizaci.
pub fn clean(exe: &Path) {
    let _ = fs::remove_file(beside(exe, ".stara"));
}

/// Hlídá nové verze, dokud aplikace běží.
pub struct Updater {
    last: Arc<Mutex<Outcome>>,
}

impl Updater {
    /// `changed` zavolá po každé kontrole a po stažení nové verze pořád dokola,
    /// dokud se aplikace nespustí znovu.
    pub fn start(exe: PathBuf, current: Version, changed: impl Fn() + Send + 'static) -> Self {
        let last = Arc::new(Mutex::new(Ok(None)));
        let shared = last.clone();
        thread::spawn(move || {
            thread::sleep(FIRST);
            clean(&exe);
            loop {
                let outcome = run(RELEASES, &exe, current);
                let wait = match &outcome {
                    Ok(Some(_)) => break *shared.lock().unwrap() = outcome,
                    Ok(None) => AGAIN,
                    Err(_) => AFTER_ERROR,
                };
                *shared.lock().unwrap() = outcome;
                changed();
                thread::sleep(wait);
            }
            loop {
                changed();
                thread::sleep(REMIND);
            }
        });
        Self { last }
    }

    pub fn last(&self) -> Outcome {
        self.last.lock().unwrap().clone()
    }
}
