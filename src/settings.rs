//! Nastavení aplikace v jednom souboru JSON.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::shortcut;
use crate::store::write_atomic;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    White,
    Dark,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Writing {
    Hand,
    Print,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shortcut: String,
    pub paper: Paper,
    pub writing: Writing,
    pub on_top: bool,
    pub zoom: f32,
    /// x, y, šířka, výška v bodech obrazovky.
    pub window: Option<[i32; 4]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: shortcut::DEFAULT.into(),
            paper: Paper::White,
            writing: Writing::Hand,
            on_top: false,
            zoom: 1.0,
            window: None,
        }
    }
}

impl Settings {
    /// Chybějící nebo poškozený soubor nikdy nesmí zabránit v psaní.
    pub fn load(path: &Path) -> Self {
        let mut s: Self = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        s.zoom = s.zoom.clamp(0.6, 3.0);
        s
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}
