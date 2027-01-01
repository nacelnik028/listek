use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use listek::link::{Identity, Link, MAX_MESSAGE};
use listek::store::Store;
use listek::sync::{Answer, Ask, fingerprint};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, Error, SignatureScheme, StreamOwned};
use tempfile::TempDir;

const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// Totéž, co dělá mobil: věří jen certifikátu, jehož otisk má z QR kódu.
#[derive(Debug)]
struct Pinned(String);

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self, cert: &CertificateDer, _: &[CertificateDer], _: &ServerName, _: &[u8], _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let digest = ring::digest::digest(&ring::digest::SHA256, cert);
        let hex: String = digest.as_ref().iter().map(|b| format!("{b:02X}")).collect();
        if hex == self.0 { Ok(ServerCertVerified::assertion()) } else { Err(Error::General("cizí počítač".into())) }
    }
    fn verify_tls12_signature(
        &self, m: &[u8], c: &CertificateDer, d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &listek::link::provider().signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self, m: &[u8], c: &CertificateDer, d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &listek::link::provider().signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        listek::link::provider().signature_verification_algorithms.supported_schemes()
    }
}

struct Phone(StreamOwned<ClientConnection, TcpStream>);

impl Phone {
    /// `code` je obsah QR kódu.
    fn dial(code: &str) -> Phone {
        let parts: Vec<&str> = code.split(':').collect();
        let config = ClientConfig::builder_with_provider(listek::link::provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned(parts[3].into())))
            .with_no_client_auth();
        let socket = TcpStream::connect((HOME, parts[2].parse::<u16>().unwrap())).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let name = ServerName::try_from("listek").unwrap();
        Phone(StreamOwned::new(ClientConnection::new(Arc::new(config), name).unwrap(), socket))
    }

    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.0.write_all(&(bytes.len() as u32).to_be_bytes())?;
        self.0.write_all(bytes)?;
        self.0.flush()
    }

    fn ask(&mut self, ask: &Ask) -> std::io::Result<Answer> {
        self.send(&serde_json::to_vec(ask)?)?;
        let mut size = [0; 4];
        self.0.read_exact(&mut size)?;
        let mut body = vec![0; u32::from_be_bytes(size) as usize];
        self.0.read_exact(&mut body)?;
        Ok(serde_json::from_slice(&body)?)
    }

    fn hello(&mut self, code: &str) -> std::io::Result<Answer> {
        let token = code.rsplit(':').next().unwrap().into();
        self.ask(&Ask::Hello { token, device: "Pixel".into() })
    }
}

struct Home {
    dir: TempDir,
    identity: Identity,
    link: Link,
    changes: Arc<AtomicUsize>,
}

fn home() -> Home {
    let dir = TempDir::new().unwrap();
    let identity = Identity::create().unwrap();
    let changes = Arc::new(AtomicUsize::new(0));
    let seen = changes.clone();
    let link = Link::start(&identity, dir.path(), HOME, 0, move || {
        seen.fetch_add(1, Ordering::SeqCst);
    })
    .unwrap();
    Home { dir, identity, link, changes }
}

impl Home {
    fn code(&self) -> String {
        self.link.code(&self.identity, &[HOME])
    }
}

#[test]
fn phone_with_the_code_exchanges_notes() {
    let h = home();
    let code = h.code();
    let mut phone = Phone::dial(&code);
    assert!(matches!(phone.hello(&code).unwrap(), Answer::Welcome { .. }));
    let id = "2027-01-01 12.00.00.txt";
    let put = Ask::Put { id: id.into(), text: "z mobilu".into(), marks: vec![], modified: 1, expect: None };
    assert_eq!(phone.ask(&put).unwrap(), Answer::Done { hash: Some(fingerprint("z mobilu", &[])) });
    assert_eq!(Store::open(h.dir.path()).unwrap().get(id).unwrap().text, "z mobilu");
    assert_eq!(h.link.device().as_deref(), Some("Pixel"));
    assert!(h.changes.load(Ordering::SeqCst) >= 2);

    // Druhé spojení vedle prvního, třeba z úlohy na pozadí.
    let mut second = Phone::dial(&code);
    second.hello(&code).unwrap();
    let Answer::List { notes, .. } = second.ask(&Ask::List { known: None }).unwrap() else { panic!() };
    assert_eq!(notes.len(), 1);
}

#[test]
fn stranger_gets_nothing() {
    let h = home();
    let code = h.code();
    let (front, token) = code.rsplit_once(':').unwrap();
    let wrong = format!("{front}:{}", "0".repeat(token.len()));
    assert!(Phone::dial(&code).hello(&wrong).is_err());
    assert!(Phone::dial(&code).hello(&format!("{front}:")).is_err());
    assert!(Phone::dial(&code).ask(&Ask::List { known: None }).is_err());
    // Přihlášku delší než pár stovek bajtů nikdo nečte.
    let mut phone = Phone::dial(&code);
    let long = Ask::Hello { token: token.into(), device: "x".repeat(100_000) };
    assert!(phone.ask(&long).is_err());
    assert!(h.link.device().is_none());
}

#[test]
fn phone_refuses_another_computer() {
    let (h, other) = (home(), home());
    let code = h.code();
    let port = |c: &str| c.split(':').nth(2).unwrap().to_owned();
    let mixed = code.replacen(&port(&code), &port(&other.code()), 1);
    assert!(Phone::dial(&mixed).hello(&code).is_err());
}

#[test]
fn nonsense_only_ends_that_connection() {
    let h = home();
    let code = h.code();
    let mut raw = TcpStream::connect((HOME, h.link.port())).unwrap();
    let _ = raw.write_all(b"GET / HTTP/1.1\r\n\r\n");
    let mut phone = Phone::dial(&code);
    phone.hello(&code).unwrap();
    phone.0.write_all(&(MAX_MESSAGE as u32 + 1).to_be_bytes()).unwrap();
    assert!(phone.ask(&Ask::List { known: None }).is_err());
    let mut phone = Phone::dial(&code);
    phone.hello(&code).unwrap();
    phone.send(b"{\"op\":\"format\"}").unwrap();
    assert!(Phone::dial(&code).hello(&code).is_ok());
}

#[test]
fn computer_answers_only_its_own_phone_when_searched() {
    let h = home();
    let socket = UdpSocket::bind((HOME, 0)).unwrap();
    socket.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
    let code = h.code();
    let mark = &code.split(':').nth(3).unwrap()[..16];
    let call = |who: &str| {
        socket.send_to(format!("LISTEK?{who}").as_bytes(), (HOME, h.link.search_port())).unwrap();
        let mut buffer = [0; 64];
        socket.recv_from(&mut buffer).map(|(n, _)| String::from_utf8_lossy(&buffer[..n]).into_owned())
    };
    assert!(call("0123456789ABCDEF").is_err());
    assert_eq!(call(mark).unwrap(), format!("LISTEK!{mark}:{}", h.link.port()));
}

#[test]
fn identity_survives_restart_and_code_fits_a_small_qr() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("mobil.json");
    assert!(Identity::load(&path).is_none());
    let identity = Identity::create().unwrap();
    identity.save(&path).unwrap();
    let again = Identity::load(&path).unwrap();
    let link = Link::start(&again, dir.path(), HOME, 0, || {}).unwrap();
    let code = link.code(&again, &[Ipv4Addr::new(192, 168, 100, 200), Ipv4Addr::new(10, 0, 0, 1)]);
    assert!(code.starts_with("LISTEK1:192.168.100.200+10.0.0.1:"));
    assert_eq!(code, link.code(&identity, &[Ipv4Addr::new(192, 168, 100, 200), Ipv4Addr::new(10, 0, 0, 1)]));
    let qr = qrcodegen::QrCode::encode_text(&code, qrcodegen::QrCodeEcc::Medium).unwrap();
    assert!(qr.version().value() <= 7, "{}", qr.version().value());
    assert_ne!(Identity::create().unwrap().code_secret(), identity.code_secret());
    std::fs::write(&path, "poškozené").unwrap();
    assert!(Identity::load(&path).is_none());
}

#[test]
fn disconnected_computer_stops_listening() {
    let h = home();
    let (code, port) = (h.code(), h.link.port());
    let mut phone = Phone::dial(&code);
    phone.hello(&code).unwrap();
    drop(h.link);
    assert!(phone.ask(&Ask::List { known: None }).is_err());
    std::thread::sleep(Duration::from_millis(50));
    assert!(TcpStream::connect_timeout(&(HOME, port).into(), Duration::from_millis(300)).is_err());
}
