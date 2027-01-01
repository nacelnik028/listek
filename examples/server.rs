//! Zkušební protějšek pro mobil: `cargo run --example server -- <složka> [port]`.
//! Čeká jen na tomhle počítači, vypíše obsah QR kódu a skončí se vstupem.

use std::net::Ipv4Addr;
use std::path::PathBuf;

use listek::link::{Identity, Link};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().expect("chybí složka"));
    let port = args.next().map_or(0, |p| p.parse().expect("port je číslo"));
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(".mobil.json");
    let identity = match Identity::load(&path) {
        Some(identity) => identity,
        None => Identity::create().and_then(|i| i.save(&path).map(|()| i))?,
    };
    let link = Link::start(&identity, &folder, Ipv4Addr::LOCALHOST, port, || {})?;
    println!("{}", link.code(&identity, &[Ipv4Addr::LOCALHOST]));
    std::io::copy(&mut std::io::stdin(), &mut std::io::sink())?;
    Ok(())
}
