//! Settings kept between launches, in `settings.json` in the platform's
//! config folder (`~/.config/doqup` on Linux, `~/Library/Application
//! Support/doqup` on macOS, `%APPDATA%\doqup` on Windows).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::render::Flavor;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` until the user picks one: follow the system's appearance.
    pub dark: Option<bool>,
    pub gfm: bool,
    pub pandoc: bool,
    pub extra: bool,
    pub window: Option<WindowState>,
    /// The Bookmark Manager's window.
    pub manager_window: Option<WindowState>,
    /// The share of the Bookmark Manager's width its list takes.
    pub manager_split: Option<f64>,
    /// The Find in Repo window.
    pub finder_window: Option<WindowState>,
    /// The command line that opens a document for editing; `%s` is its path.
    pub editor: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let flavor = Flavor::default();
        Settings {
            dark: None,
            gfm: flavor.gfm,
            pandoc: flavor.pandoc,
            extra: flavor.extra,
            window: None,
            manager_window: None,
            manager_split: None,
            finder_window: None,
            editor: None,
        }
    }
}

/// The window's size when not maximized, in logical pixels, whether it was
/// maximized, and where it was then, if that is known: the top left corner
/// of its frame, in physical pixels of the whole desktop.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub maximized: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
}

pub const MIN_WIDTH: f64 = 420.0;
pub const MIN_HEIGHT: f64 = 300.0;
const MAX_SIDE: f64 = 16384.0;

impl WindowState {
    /// The state, or `None` if a damaged or hand-edited file gives a size no
    /// window could have.
    pub fn sane(self) -> Option<WindowState> {
        let ok = |v: f64, min: f64| v.is_finite() && (min..=MAX_SIDE).contains(&v);
        (ok(self.width, MIN_WIDTH) && ok(self.height, MIN_HEIGHT)).then_some(self)
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("doqup").join("settings.json"))
    }

    /// Reads the settings; any problem (no file yet, unreadable, invalid)
    /// gives the defaults rather than stopping the program.
    pub fn load_from(path: &Path) -> Settings {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Writes the settings, replacing the file in one step so a crash cannot
    /// leave it half written.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("settings serialize"))?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("doqup-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("sub").join("settings.json")
    }

    #[test]
    fn round_trip() {
        let path = temp_path("round-trip");
        let s = Settings {
            dark: Some(true),
            gfm: false,
            pandoc: true,
            extra: false,
            window: Some(WindowState { width: 1200.0, height: 900.0, maximized: true, x: None, y: None }),
            manager_window: Some(WindowState { width: 700.0, height: 500.0, maximized: false, x: None, y: None }),
            manager_split: Some(0.4),
            finder_window: Some(WindowState {
                width: 600.0,
                height: 400.0,
                maximized: true,
                x: Some(-1200),
                y: Some(40),
            }),
            editor: Some("gvim %s".into()),
        };
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), s);
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn missing_or_damaged_file_gives_defaults() {
        let path = temp_path("damaged");
        assert_eq!(Settings::load_from(&path), Settings::default());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{ not json").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = serde_json::from_str(r#"{"gfm": false}"#).unwrap();
        assert_eq!(s, Settings { gfm: false, ..Settings::default() });
        assert_eq!(s.dark, None);
        assert!(s.pandoc && s.extra);
    }

    #[test]
    fn defaults_have_every_toggle_on_and_follow_system_theme() {
        let s = Settings::default();
        assert!(s.gfm && s.pandoc && s.extra);
        assert_eq!(s.dark, None);
    }

    #[test]
    fn insane_window_sizes_are_dropped() {
        let w = |width, height| WindowState { width, height, maximized: false, x: None, y: None };
        assert!(w(1000.0, 800.0).sane().is_some());
        assert!(w(10.0, 800.0).sane().is_none());
        assert!(w(1000.0, f64::NAN).sane().is_none());
        assert!(w(1e9, 800.0).sane().is_none());
    }
}
