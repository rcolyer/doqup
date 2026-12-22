//! Native file dialogs.
//!
//! On Linux these are GTK's own `FileChooserNative` (which uses the desktop
//! portal where there is one), run on the main thread that also runs the
//! window: rfd's GTK backend starts a second GTK thread, which deadlocks
//! against tao's. Windows and macOS use rfd.

use std::path::{Path, PathBuf};

use tao::window::Window;

pub const MARKDOWN_EXTENSIONS: &[&str] =
    &["md", "markdown", "mdown", "mkd", "mkdn", "mdwn", "mdtxt", "mdtext", "rmd", "qmd", "txt"];

#[cfg(target_os = "linux")]
pub fn open_markdown(window: &Window, dir: Option<&Path>) -> Option<PathBuf> {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;

    let dialog = gtk::FileChooserNative::new(
        Some("Open Markdown"),
        Some(window.gtk_window()),
        gtk::FileChooserAction::Open,
        Some("_Open"),
        Some("_Cancel"),
    );
    let md = gtk::FileFilter::new();
    md.set_name(Some("Markdown"));
    for ext in MARKDOWN_EXTENSIONS {
        md.add_pattern(&format!("*.{ext}"));
        md.add_pattern(&format!("*.{}", ext.to_ascii_uppercase()));
    }
    dialog.add_filter(md);
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    dialog.add_filter(all);
    if let Some(dir) = dir {
        let _ = dialog.set_current_folder(dir);
    }
    let response = dialog.run();
    let file = (response == gtk::ResponseType::Accept).then(|| dialog.filename()).flatten();
    dialog.destroy();
    file
}

/// Asks for a folder, starting in `dir`.
#[cfg(target_os = "linux")]
pub fn pick_folder(window: &Window, title: &str, dir: Option<&Path>) -> Option<PathBuf> {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;

    let dialog = gtk::FileChooserNative::new(
        Some(title),
        Some(window.gtk_window()),
        gtk::FileChooserAction::SelectFolder,
        Some("_Select"),
        Some("_Cancel"),
    );
    if let Some(dir) = dir {
        let _ = dialog.set_current_folder(dir);
    }
    let response = dialog.run();
    let folder = (response == gtk::ResponseType::Accept).then(|| dialog.filename()).flatten();
    dialog.destroy();
    folder
}

#[cfg(target_os = "linux")]
pub fn save_pdf(window: &Window, dir: Option<&Path>, name: &str) -> Option<PathBuf> {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;

    let dialog = gtk::FileChooserNative::new(
        Some("Export PDF"),
        Some(window.gtk_window()),
        gtk::FileChooserAction::Save,
        Some("_Export"),
        Some("_Cancel"),
    );
    dialog.set_do_overwrite_confirmation(true);
    let pdf = gtk::FileFilter::new();
    pdf.set_name(Some("PDF"));
    pdf.add_pattern("*.pdf");
    pdf.add_pattern("*.PDF");
    dialog.add_filter(pdf);
    if let Some(dir) = dir {
        let _ = dialog.set_current_folder(dir);
    }
    dialog.set_current_name(name);
    let response = dialog.run();
    let file = (response == gtk::ResponseType::Accept).then(|| dialog.filename()).flatten();
    dialog.destroy();
    file
}

/// Asks where to save an image, offering `suggested`: a folder and a name.
#[cfg(target_os = "linux")]
pub fn save_image(parent: &impl gtk::glib::object::IsA<gtk::Window>, suggested: &Path) -> Option<PathBuf> {
    use gtk::prelude::*;

    let dialog = gtk::FileChooserNative::new(
        Some("Save Image"),
        Some(parent),
        gtk::FileChooserAction::Save,
        Some("_Save"),
        Some("_Cancel"),
    );
    dialog.set_do_overwrite_confirmation(true);
    if let Some(dir) = suggested.parent() {
        let _ = dialog.set_current_folder(dir);
    }
    if let Some(name) = suggested.file_name() {
        dialog.set_current_name(&name.to_string_lossy());
    }
    let response = dialog.run();
    let file = (response == gtk::ResponseType::Accept).then(|| dialog.filename()).flatten();
    dialog.destroy();
    file
}

#[cfg(not(target_os = "linux"))]
pub fn open_markdown(window: &Window, dir: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title("Open Markdown")
        .add_filter("Markdown", MARKDOWN_EXTENSIONS)
        .add_filter("All files", &["*"])
        .set_parent(window);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_file()
}

#[cfg(not(target_os = "linux"))]
pub fn pick_folder(window: &Window, title: &str, dir: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(title).set_parent(window);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder()
}

#[cfg(not(target_os = "linux"))]
pub fn save_pdf(window: &Window, dir: Option<&Path>, name: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title("Export PDF")
        .add_filter("PDF", &["pdf"])
        .set_file_name(name)
        .set_parent(window);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file()
}

/// Asks where to save an image, offering `suggested`: a folder and a name.
#[cfg(target_os = "macos")]
pub fn save_image(suggested: &Path) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title("Save Image");
    if let Some(dir) = suggested.parent() {
        dialog = dialog.set_directory(dir);
    }
    if let Some(name) = suggested.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    dialog.save_file()
}
