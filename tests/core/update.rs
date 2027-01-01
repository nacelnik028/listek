use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;

use listek::update::{Version, about, clean, run};
use ring::digest;

/// Stránka s vydáními jako na GitHubu. Zná verzi 0.1.8 a nic jiného.
fn releases(sha256: &str, program: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/releases", listener.local_addr().unwrap());
    let news = format!(r#"{{"version":"0.1.8","sha256":"{sha256}"}}"#);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut ask = Vec::new();
            while !ask.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                ask.push(byte[0]);
            }
            let ask = String::from_utf8(ask).unwrap();
            let (status, body) = match ask.split(' ').nth(1).unwrap() {
                "/releases/latest/download/verze.json" => ("200 OK", news.as_bytes()),
                "/releases/download/v0.1.8/listek.exe" => ("200 OK", program),
                _ => ("404 Not Found", &b""[..]),
            };
            write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            stream.write_all(body).unwrap();
        }
    });
    address
}

fn sha256(data: &[u8]) -> String {
    digest::digest(&digest::SHA256, data).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn installed() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("listek.exe");
    std::fs::write(&exe, "stará").unwrap();
    (dir, exe)
}

fn files(dir: &tempfile::TempDir) -> usize {
    std::fs::read_dir(dir.path()).unwrap().count()
}

fn v(text: &str) -> Version {
    text.parse().unwrap()
}

#[test]
fn versions_are_compared_as_numbers() {
    assert!(v("0.1.10") > v("0.1.9"));
    assert!(v("1.0.0") > v("0.9.99"));
    assert_eq!(v("0.1.10").to_string(), "0.1.10");
}

#[test]
fn strange_versions_are_refused() {
    // Verze se skládá do adresy, ze které se stahuje program.
    for text in ["", "0.1", "0.1.2.3", "0.1.x", "0.1.+2", "0.1.2-beta", "../../0.1.2", "0.1.2/../3"] {
        assert!(text.parse::<Version>().is_err(), "{text}");
    }
}

#[test]
fn newer_version_takes_the_place_of_the_running_one() {
    let (dir, exe) = installed();
    let address = releases(&sha256(b"nova"), b"nova");
    assert_eq!(run(&address, &exe, v("0.1.7")), Ok(Some(v("0.1.8"))));
    assert_eq!(std::fs::read(&exe).unwrap(), b"nova");
    // Stará ještě běží, smaže ji až ta nová.
    assert_eq!(files(&dir), 2);
    clean(&exe);
    assert_eq!(files(&dir), 1);
    assert_eq!(std::fs::read(&exe).unwrap(), b"nova");
}

#[test]
fn same_or_older_version_changes_nothing() {
    let (dir, exe) = installed();
    let address = releases(&sha256(b"nova"), b"nova");
    assert_eq!(run(&address, &exe, v("0.1.8")), Ok(None));
    assert_eq!(run(&address, &exe, v("0.2.0")), Ok(None));
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "stará");
    assert_eq!(files(&dir), 1);
}

#[test]
fn damaged_download_is_thrown_away() {
    let (dir, exe) = installed();
    let address = releases(&sha256(b"nova"), b"nov");
    assert!(run(&address, &exe, v("0.1.7")).is_err());
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "stará");
    assert_eq!(files(&dir), 1);
}

#[test]
fn without_internet_everything_stays() {
    let (dir, exe) = installed();
    assert!(run("http://127.0.0.1:1/releases", &exe, v("0.1.7")).is_err());
    assert_eq!(files(&dir), 1);
}

#[test]
fn settings_say_what_is_going_on() {
    let now = Some(v("0.1.7"));
    assert_eq!(about(None, &Ok(None)), "Sestaveno na tomhle počítači, samo se neaktualizuje.");
    assert_eq!(about(now, &Ok(None)), "Verze 0.1.7, aktualizuje se sama.");
    assert_eq!(about(now, &Ok(Some(v("0.1.8")))), "Verze 0.1.7. Novější 0.1.8 se zapne, až okno schováš.");
    assert_eq!(about(now, &Err("není internet".into())), "Verze 0.1.7. Aktualizace se nepovedla: není internet");
}
