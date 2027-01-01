//! Parametry příkazové řádky.

use std::ffi::OsString;
use std::net::Ipv4Addr;
use std::path::PathBuf;

#[derive(Debug, PartialEq, Default)]
pub struct Args {
    /// Po spuštění jen čekat v liště, používá se při startu Windows.
    pub hidden: bool,
    /// Jiná složka s lístky, nastavení se pak ukládá do ní.
    pub folder: Option<PathBuf>,
    /// Na které adrese čekat na mobil. Hodí se hlavně na zkoušení bez sítě.
    pub address: Option<Ipv4Addr>,
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--skryte") => out.hidden = true,
            Some("--slozka") => {
                out.folder = Some(args.next().ok_or("Za --slozka chybí cesta ke složce.")?.into());
            }
            Some("--adresa") => {
                let address = args.next().and_then(|a| a.to_str()?.parse().ok());
                out.address = Some(address.ok_or("Za --adresa chybí adresa jako 192.168.1.20.")?);
            }
            _ => {
                let arg = arg.to_string_lossy();
                return Err(format!("Neznámý parametr {arg}. Použít jde --skryte, --slozka a --adresa."));
            }
        }
    }
    Ok(out)
}

/// Příkaz, kterým aplikaci spustí Windows po přihlášení.
pub fn autostart_command(exe: &str, args: &Args) -> String {
    let mut command = format!("\"{exe}\" --skryte");
    if let Some(folder) = &args.folder {
        command += &format!(" --slozka \"{}\"", folder.display());
    }
    command
}
