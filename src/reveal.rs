//! Shows a file in the system's file browser: its folder opened, with the
//! file selected where the platform allows.

use std::path::Path;

/// Opens the file browser at `path`'s folder. Problems found later (Linux)
/// fall back to opening the folder plainly; problems found now are returned.
#[cfg(target_os = "windows")]
pub fn reveal(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Explorer reads its own command line: the path in quotes after the comma.
    // Its exit code means nothing, so it is not waited for.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
pub fn reveal(path: &Path) -> Result<(), String> {
    // Finder, with the file selected.
    std::process::Command::new("open").arg("-R").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Asks the file manager over D-Bus (org.freedesktop.FileManager1, which
/// Nautilus, Dolphin, Nemo, Caja, Thunar and others provide) to show the
/// file selected; without one, opens the folder with `xdg-open`.
#[cfg(target_os = "linux")]
pub fn reveal(path: &Path) -> Result<(), String> {
    use gtk::gio;
    use gtk::gio::prelude::*;

    let dir = path.parent().unwrap_or(path).to_path_buf();
    let plain = move || {
        if let Err(e) = open::that_detached(&dir) {
            eprintln!("doqup: cannot open {}: {e}", dir.display());
        }
    };
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        plain();
        return Ok(());
    };
    let uri = gio::File::for_path(path).uri().to_string();
    bus.call(
        Some("org.freedesktop.FileManager1"),
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1",
        "ShowItems",
        Some(&(vec![uri], "").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        None::<&gio::Cancellable>,
        move |result| {
            if result.is_err() {
                plain();
            }
        },
    );
    Ok(())
}
