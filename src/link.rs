//! Šifrované spojení s mobilem po domácí síti. Mobil zná z QR kódu otisk našeho
//! certifikátu a heslo, takže si obě strany ověří, že mluví s tou pravou.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use ring::digest::{SHA256, digest};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde::{Deserialize, Serialize};

use crate::store::write_atomic;
use crate::sync::{Answer, Ask, Desk, hex};

/// Port, na kterém mobil počítač zkouší najít jako první.
pub const PORT: u16 = 47821;
pub const MAX_MESSAGE: usize = 32 * 1024 * 1024;
const MAX_HELLO: usize = 1024;
const MAX_PHONES: usize = 8;
/// Tolik znaků otisku stačí k tomu, aby mobil poznal svůj počítač.
const SHORT: usize = 16;

/// Totožnost počítače vůči mobilu. Kdo má `token`, dostane se k lístkům.
#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
    token: String,
    /// Naposledy připojený mobil.
    pub device: Option<String>,
}

impl Identity {
    pub fn create() -> io::Result<Self> {
        let made = rcgen::generate_simple_self_signed(["listek".to_owned()]).map_err(io::Error::other)?;
        let mut token = [0; 16];
        SystemRandom::new().fill(&mut token).map_err(|_| io::Error::other("chybí náhodná čísla"))?;
        Ok(Self {
            cert: made.cert.der().to_vec(),
            key: made.signing_key.serialize_der(),
            token: hex(&token),
            device: None,
        })
    }

    pub fn load(path: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_atomic(path, &serde_json::to_vec(self)?)
    }

    fn mark(&self) -> String {
        hex(digest(&SHA256, &self.cert).as_ref())
    }

    /// Tajná část QR kódu: otisk certifikátu a heslo.
    pub fn code_secret(&self) -> String {
        format!("{}:{}", self.mark(), self.token)
    }
}

/// Běžící naslouchání. Zahozením skončí i otevřená spojení.
pub struct Link {
    shared: Arc<Shared>,
    bind: Ipv4Addr,
    port: u16,
    search_port: u16,
}

struct Shared {
    stop: AtomicBool,
    desk: Mutex<Desk>,
    token: String,
    device: Mutex<Option<String>>,
    sockets: Mutex<HashMap<u64, TcpStream>>,
    on_event: Box<dyn Fn() + Send + Sync>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Postkvantovou výměnu klíčů Android zatím neumí, `ring` tu stačí.
#[allow(deprecated)]
pub fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

impl Link {
    /// `on_event` se volá, když mobil něco změnil nebo se připojil jiný.
    pub fn start(
        identity: &Identity,
        notes: &Path,
        bind: Ipv4Addr,
        port: u16,
        on_event: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let chain = vec![CertificateDer::from(identity.cert.clone())];
        let key = PrivatePkcs8KeyDer::from(identity.key.clone()).into();
        let config = ServerConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .and_then(|c| c.with_no_client_auth().with_single_cert(chain, key))
            .map_err(io::Error::other)?;
        let listener = TcpListener::bind((bind, port)).or_else(|_| TcpListener::bind((bind, 0)))?;
        let port = listener.local_addr()?.port();
        let search = UdpSocket::bind((bind, port))?;
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            desk: Mutex::new(Desk::open(notes)?),
            token: identity.token.clone(),
            device: Mutex::new(identity.device.clone()),
            sockets: Mutex::new(HashMap::new()),
            on_event: Box::new(on_event),
        });
        let link = Self { shared: shared.clone(), bind, port, search_port: search.local_addr()?.port() };
        let mark = identity.mark()[..SHORT].to_owned();
        let for_search = shared.clone();
        thread::spawn(move || answer_searches(&search, &for_search.stop, &mark, port));
        thread::spawn(move || accept(&listener, &shared, &Arc::new(config)));
        Ok(link)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn search_port(&self) -> u16 {
        self.search_port
    }

    pub fn device(&self) -> Option<String> {
        lock(&self.shared.device).clone()
    }

    /// Obsah QR kódu. Jen velká písmena a číslice, aby byl kód malý.
    pub fn code(&self, identity: &Identity, addresses: &[Ipv4Addr]) -> String {
        let addresses: Vec<String> = addresses.iter().map(Ipv4Addr::to_string).collect();
        format!("LISTEK1:{}:{}:{}", addresses.join("+"), self.port, identity.code_secret())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        for socket in lock(&self.shared.sockets).values() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        // Obě vlákna čekají na síť, tak se jim samy ozveme.
        let here = if self.bind.is_unspecified() { Ipv4Addr::LOCALHOST } else { self.bind };
        let _ = TcpStream::connect_timeout(&(here, self.port).into(), Duration::from_millis(200));
        if let Ok(socket) = UdpSocket::bind((here, 0)) {
            let _ = socket.send_to(b"", (here, self.search_port));
        }
    }
}

/// Adresa, pod kterou počítač v domácí síti vidí ostatní. Nic se tím neposílá.
pub fn home_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Mobil, kterému router mezitím změnil adresu počítače, se zeptá celé sítě.
fn answer_searches(socket: &UdpSocket, stop: &AtomicBool, mark: &str, port: u16) {
    let (question, answer) = (format!("LISTEK?{mark}"), format!("LISTEK!{mark}:{port}"));
    let mut buffer = [0; 64];
    loop {
        let got = socket.recv_from(&mut buffer);
        if stop.load(Ordering::SeqCst) {
            return;
        }
        match got {
            Ok((n, from)) if &buffer[..n] == question.as_bytes() => {
                let _ = socket.send_to(answer.as_bytes(), from);
            }
            Ok(_) => {}
            // Windows tu hlásí i to, že se odpověď nedoručila.
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>, config: &Arc<ServerConfig>) {
    for number in 0_u64.. {
        let got = listener.accept();
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok((socket, _)) = got else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        {
            let mut sockets = lock(&shared.sockets);
            let Ok(copy) = socket.try_clone() else { continue };
            if sockets.len() >= MAX_PHONES {
                continue;
            }
            sockets.insert(number, copy);
        }
        let (shared, config) = (shared.clone(), config.clone());
        thread::spawn(move || {
            // Jakákoli chyba ukončí jen tohle jedno spojení, mobil si zavolá znovu.
            let _ = serve(socket, &shared, config);
            lock(&shared.sockets).remove(&number);
        });
    }
}

fn serve(socket: TcpStream, shared: &Shared, config: Arc<ServerConfig>) -> io::Result<()> {
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    let tls = ServerConnection::new(config).map_err(io::Error::other)?;
    let mut stream = StreamOwned::new(tls, socket);

    let Ask::Hello { token, device } = receive(&mut stream, MAX_HELLO)? else {
        return Err(io::ErrorKind::PermissionDenied.into());
    };
    if !same_secret(token.as_bytes(), shared.token.as_bytes()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let device = Some(device.chars().filter(|c| !c.is_control()).take(40).collect::<String>());
    let new = std::mem::replace(&mut *lock(&shared.device), device.clone()) != device;
    if new {
        (shared.on_event)();
    }
    let computer = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "počítač".into());
    send(&mut stream, &Answer::Welcome { computer })?;

    stream.sock.set_read_timeout(Some(Duration::from_secs(60)))?;
    while !shared.stop.load(Ordering::SeqCst) {
        let ask: Ask = receive(&mut stream, MAX_MESSAGE)?;
        let (answer, changed) = lock(&shared.desk).answer(ask);
        if changed {
            (shared.on_event)();
        }
        send(&mut stream, &answer)?;
    }
    Ok(())
}

/// Trvá stejně dlouho, ať se liší kterýkoli znak.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (a, b)| diff | (a ^ b)) == 0
}

fn receive<T: for<'a> Deserialize<'a>>(stream: &mut impl Read, limit: usize) -> io::Result<T> {
    let mut size = [0; 4];
    stream.read_exact(&mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    if size > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = Vec::new();
    stream.take(size as u64).read_to_end(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

fn send(stream: &mut impl Write, answer: &Answer) -> io::Result<()> {
    let body = serde_json::to_vec(answer)?;
    stream.write_all(&(body.len() as u32).to_be_bytes())?;
    stream.write_all(&body)?;
    stream.flush()
}
