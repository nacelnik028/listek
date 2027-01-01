#![windows_subsystem = "windows"]

use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use listek::args::{self, Args};
use listek::notebook::Notebook;
use listek::platform::{Instance, error_box};
use listek::settings::Settings;
use listek::shell::{self, Shell};
use listek::store::Store;

fn main() {
    if let Err(problem) = run() {
        error_box(&problem);
    }
}

fn run() -> Result<(), String> {
    // Aktualizace soubor za běhu přejmenuje, cesta se proto musí zjistit předem.
    let exe = std::env::current_exe();
    let args = args::parse(std::env::args_os().skip(1))?;
    let (notes, settings_path) = folders(&args)?;
    let Some(instance) = Instance::acquire(&instance_name(&notes)) else {
        return Ok(());
    };
    let store =
        Store::open(&notes).map_err(|e| format!("Nejde otevřít složku s lístky {}:\n{e}", notes.display()))?;
    let notebook = Notebook::new(store, Settings::load(&settings_path));

    let mut options = shell::options();
    if args.hidden {
        options.viewport = options.viewport.with_active(false);
    }
    let restart = Rc::new(Cell::new(false));
    let (again, asked, place) = (args.hidden_again(), restart.clone(), &instance);
    eframe::run_native(
        "Lístek",
        options,
        Box::new(move |cc| Ok(Box::new(Shell::new(cc, notebook, args, settings_path, place, asked)?))),
    )
    .map_err(|e| format!("Okno nejde otevřít:\n{e}"))?;

    if restart.get() {
        instance.release();
        exe.and_then(|exe| Command::new(exe).args(again).spawn())
            .map_err(|e| format!("Nová verze se nespustila, zapni Lístek znovu:\n{e}"))?;
    }
    Ok(())
}

fn folders(args: &Args) -> Result<(PathBuf, PathBuf), String> {
    if let Some(folder) = &args.folder {
        let folder = std::path::absolute(folder).map_err(|e| e.to_string())?;
        let settings = folder.join(".nastaveni.json");
        return Ok((folder, settings));
    }
    let documents = dirs::document_dir().ok_or("Nejde najít složku Dokumenty.")?;
    let config = dirs::config_dir().ok_or("Nejde najít složku pro nastavení.")?;
    Ok((documents.join("Lístek"), config.join("Lístek").join("nastaveni.json")))
}

/// Každá složka s lístky má vlastní běžící kopii.
fn instance_name(notes: &std::path::Path) -> String {
    format!("listek-{:08x}", listek::paper::seed_of(&notes.to_string_lossy().to_lowercase()))
}
