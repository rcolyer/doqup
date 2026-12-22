// Release builds on Windows are GUI apps: no console window.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod about;
mod bookmarks;
mod context_menu;
mod dialogs;
mod editor;
mod finder;
mod highlight;
mod history;
mod icon;
mod manager;
mod menu;
mod pandoc;
mod pdf;
#[cfg(target_os = "linux")]
mod pdf_links;
mod refs;
mod render;
mod reveal;
mod search;
mod serve;
mod settings;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Theme, Window, WindowBuilder};
use wry::{DragDropEvent, WebView, WebViewBuilder};

use crate::bookmarks::{Bookmark, Bookmarks, Step};
use crate::history::{History, Position};
use crate::menu::AppMenu;
use crate::render::Flavor;
use crate::settings::{Settings, WindowState};

const USAGE: &str = "\
doqup - Markdown viewer

USAGE:
    doqup [OPTIONS] [FILE]

OPTIONS:
    --pdf <OUT>      Export FILE to the PDF file OUT and exit
    --section <ID>   Open FILE at the heading with this id
    --no-gfm         Switch GitHub Flavored Markdown off for this run
    --no-pandoc      Switch Pandoc extensions off for this run
    --no-extra       Switch highlighting of extra languages off for this run
    -h, --help       Show this help
    -V, --version    Show the version
";

pub enum UserEvent {
    Menu(muda::MenuEvent),
    Ipc(String),
    /// A message from the Bookmark Manager's page.
    ManagerIpc(String),
    /// A message from the Find in Repo page.
    FinderIpc(String),
    /// A Find in Repo search's results, by the search's number.
    FinderResults(u64, serde_json::Value),
    Navigate(String),
    /// "Open Link in New Window" in the link's menu.
    NewWindow(String),
    FileChanged,
    /// `bookmarks.json` changed, here or in another doqup.
    BookmarksChanged,
    Dropped(PathBuf),
    ExportDone(PathBuf, Result<(), String>),
    /// A message for the user, and whether it is an error.
    Toast(String, bool),
    /// Shows the window even if the page never reported ready.
    ShowWindow,
    /// Closes even if the page never answered with its reading position.
    CloseNow,
    /// Switches to other content (`App::leave`, by its number) even if the
    /// page never answered.
    LeaveNow(u64),
}

/// What the next page load is served with: shared with the protocol handler.
#[derive(Default)]
struct PageState {
    flavor: Flavor,
    /// The document's zoom.
    zoom: f64,
    doc: Option<PathBuf>,
    anchor: Option<String>,
    scroll: Option<Position>,
}

#[derive(Debug, Default)]
struct Cli {
    file: Option<PathBuf>,
    pdf: Option<PathBuf>,
    section: Option<String>,
    no_gfm: bool,
    no_pandoc: bool,
    no_extra: bool,
}

fn parse_args() -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            Some("-V" | "--version") => {
                println!("doqup {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            Some("--pdf") => cli.pdf = Some(args.next().ok_or("--pdf needs an output file")?.into()),
            Some("--section") => {
                let id = args.next().and_then(|a| a.into_string().ok());
                cli.section = Some(id.ok_or("--section needs the id of a heading")?);
            }
            Some("--no-gfm") => cli.no_gfm = true,
            Some("--no-pandoc") => cli.no_pandoc = true,
            Some("--no-extra") => cli.no_extra = true,
            // macOS passes this when launched from Finder.
            Some(s) if s.starts_with("-psn_") => {}
            Some(s) if s.starts_with('-') && s.len() > 1 => return Err(format!("unknown option {s}")),
            _ if cli.file.is_none() => cli.file = Some(arg.into()),
            _ => return Err("only one file can be opened".into()),
        }
    }
    if cli.pdf.is_some() && cli.file.is_none() {
        return Err("--pdf needs an input file".into());
    }
    Ok(cli)
}

/// Messages from the page script.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Ipc {
    /// `prefilled`: the page was served with the document already in it.
    Ready {
        #[serde(default)]
        prefilled: bool,
    },
    Rendered,
    Open,
    Reload,
    Edit,
    Preferences,
    Find,
    FindRepo,
    /// What is in the find bar, kept for the next page.
    FindText {
        text: String,
    },
    /// The editor chosen in the editor dialog; `launch`: open the document
    /// with it now.
    SetEditor {
        command: String,
        launch: bool,
    },
    /// Show the document in the system's file browser.
    BrowseLocation,
    Print,
    ExportPdf,
    Quit,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Flavor {
        gfm: bool,
        pandoc: bool,
        extra: bool,
    },
    Link {
        href: String,
    },
    /// A jump to a `#target` in the page; `heading` is its text.
    Anchor {
        anchor: String,
        heading: String,
    },
    /// The heading text of the `#target` a step went to, once shown.
    Label {
        nav: u64,
        heading: String,
    },
    /// Where history step `nav` is scrolled to.
    Scroll {
        nav: u64,
        pos: Position,
    },
    /// The page's answer to `doqup.capture`: where it is scrolled to, and
    /// the `req` it was asked with.
    Bookmark {
        req: Capture,
        nav: Option<u64>,
        pos: Position,
    },
    BookmarkAdd,
    Back,
    Forward,
    GoTo {
        index: usize,
    },
}

/// What the page's reading position is wanted for: handed to the page with
/// `doqup.capture` and back with its answer.
#[derive(Debug, Clone, Copy, serde::Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Capture {
    Add {
        track: bool,
        /// The folder to add into, else the top level.
        #[serde(default)]
        folder: Option<u64>,
    },
    Update {
        id: u64,
        track: bool,
    },
    /// Save the tracked bookmark, then close.
    Close,
    /// Save the tracked bookmark, then switch to `App::leaving`.
    Leave,
}

/// Other content to switch to, which ends the tracking of the bookmark in
/// use. Links and back and forward are not this: they are followed.
enum Leave {
    /// A file from the Open dialog, a drop, the system or Find in Repo,
    /// with the match to show for the last.
    Open { path: PathBuf, find: Option<serde_json::Value> },
    /// `manager`: opened from the Bookmark Manager.
    Bookmark { id: u64, manager: bool },
}

/// Where the view goes when content is shown.
#[derive(Debug, Clone)]
enum View {
    /// Stay where it is (live reload, toggles).
    Keep,
    /// The top, or a `#target`.
    Target(Option<String>),
    /// A scroll position (back and forward, bookmarks).
    Scroll(Position),
}

struct App {
    window: Window,
    webview: WebView,
    /// Never dropped: tearing down a GTK menu bar makes muda remove each
    /// shortcut, and GTK warns that none is installed, once per shortcut.
    /// It lives until the program ends anyway.
    menu: std::mem::ManuallyDrop<AppMenu>,
    proxy: EventLoopProxy<UserEvent>,
    flavor: Flavor,
    doc: Option<PathBuf>,
    /// The document the watcher thread checks for changes.
    watched: Arc<Mutex<Option<PathBuf>>>,
    /// The page script has started and can take content.
    ready: bool,
    /// The last content pushed has finished rendering (math, images).
    rendered: bool,
    /// Export waiting for rendering to finish.
    pending_export: Option<PathBuf>,
    exporting: bool,
    /// Back and forward.
    history: History,
    /// Where to put the view once the page is ready.
    pending_view: Option<View>,
    /// What the next page load is served with.
    page: Arc<Mutex<PageState>>,
    /// Whether the window has been shown: it starts hidden, so nothing shows
    /// before the page has its content and colours.
    shown: bool,
    /// Command line `--pdf`: quit once the export is done.
    batch: bool,
    zoom: f64,
    /// Dark appearance; also read by the protocol handler to serve the page
    /// in the right theme from its first paint.
    dark: Arc<AtomicBool>,
    settings: Settings,
    /// The window's last size when not maximized, to restore it unmaximized.
    restored_size: LogicalSize<f64>,
    /// The tracked bookmark in use, kept up to date with the browsing.
    tracking: Option<u64>,
    /// Another document is being shown: save the tracked bookmark once the
    /// page reports where it put the view.
    track_pending: bool,
    /// Waiting for the page's reading position before closing.
    closing: bool,
    /// Waiting for it before switching to this.
    leaving: Option<Leave>,
    /// Counts the waits, so an old one's time limit does not end a new one.
    leave_id: u64,
    /// The Bookmark Manager window, while open.
    manager: Option<manager::Manager>,
    /// The Find in Repo window, while open.
    finder: Option<finder::Finder>,
    /// The latest Find in Repo search, whose results are wanted.
    finder_search: u64,
    /// What was last looked for, in the page and in the repository, kept
    /// while doqup runs.
    find_text: String,
    repo_query: String,
    dirs_query: String,
    /// Where Find in Directories searches with no document open.
    start_dir: PathBuf,
    /// A match to show once the page has the document (Find in Repo).
    pending_find: Option<serde_json::Value>,
}

/// The page background, also given to the window and web view so nothing
/// of the other appearance shows while the page loads.
fn background(dark: bool) -> (u8, u8, u8, u8) {
    if dark { (0x0d, 0x11, 0x17, 0xff) } else { (0xff, 0xff, 0xff, 0xff) }
}

/// The name of a history step until the page gives the heading's text.
fn step_label(path: &Path, anchor: Option<&str>) -> String {
    let name = file_label(path);
    anchor.map(|a| format!("{name} › #{a}")).unwrap_or(name)
}

/// A document's name as the history menus show it.
fn file_label(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// A heading's text for the history menus, or the `#target` if it has none.
fn heading_label(heading: &str, anchor: &str) -> String {
    let text = heading.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        format!("#{anchor}")
    } else if text.chars().count() > 60 {
        format!("{}…", text.chars().take(59).collect::<String>())
    } else {
        text
    }
}

fn is_markdown(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "md" | "markdown" | "mdown" | "mkd" | "mkdn" | "mdwn" | "mdtxt" | "mdtext" | "text" | "txt" | "rmd" | "qmd"
    )
}

/// Starts another doqup showing `path`, with this one's toggles.
fn new_window(path: &Path, anchor: Option<&str>, flavor: Flavor) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg(path);
    if let Some(anchor) = anchor {
        cmd.args(["--section", anchor]);
    }
    for (on, option) in [(flavor.gfm, "--no-gfm"), (flavor.pandoc, "--no-pandoc"), (flavor.extra, "--no-extra")] {
        if !on {
            cmd.arg(option);
        }
    }
    let mut child = cmd.spawn()?;
    // Take note when it ends, so that no zombie stays behind.
    std::thread::spawn(move || child.wait());
    Ok(())
}

impl App {
    fn set_title(&self) {
        let title = match &self.doc {
            Some(p) => format!("{} — doqup", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()),
            None => "doqup".into(),
        };
        self.window.set_title(&title);
        self.update_find_repo();
    }

    fn js(&self, script: &str) {
        if let Err(e) = self.webview.evaluate_script(script) {
            eprintln!("doqup: script error: {e}");
        }
    }

    fn toast(&self, text: &str, error: bool) {
        if self.batch {
            if error {
                eprintln!("doqup: {text}");
            }
            return;
        }
        self.js(&format!("doqup.toast({}, {})", serde_json::to_string(text).unwrap(), error));
    }

    /// Opens `path` as a new history step. A tracked bookmark follows: for
    /// content that is not reached from the document, see `leave`.
    fn visit(&mut self, path: PathBuf, anchor: Option<String>) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let label = step_label(&path, anchor.as_deref());
        self.history.visit(path, anchor.clone(), label);
        self.show_current(View::Target(anchor));
    }

    /// Shows the current history step, moving the page to the document's
    /// folder if need be so relative links and images resolve.
    fn show_current(&mut self, view: View) {
        let Some(entry) = self.history.current().cloned() else { return };
        let dir = entry.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let url = serve::dir_url(&dir);
        let same_page = self.webview.url().map(|u| u.split('#').next() == Some(url.as_str())).unwrap_or(false);
        let same_doc = self.doc.as_ref() == Some(&entry.path);
        self.track_pending |= !same_doc && self.tracking.is_some();
        self.doc = Some(entry.path.clone());
        *self.watched.lock().unwrap() = Some(entry.path);
        self.set_title();
        if same_page && self.ready {
            match view {
                // Same document: move the view, no need to render again.
                View::Scroll(pos) if same_doc => {
                    self.js(&format!("doqup.restore({}, {})", entry.id, serde_json::to_string(&pos).unwrap()));
                    self.sync_history();
                }
                view => self.push(view),
            }
        } else {
            self.ready = false;
            self.rendered = false;
            self.prepare_page(&view);
            self.pending_view = Some(view);
            if let Err(e) = self.webview.load_url(&url) {
                eprintln!("doqup: cannot load page: {e}");
            }
        }
    }

    /// Sets what the page about to load is served with.
    fn prepare_page(&self, view: &View) {
        let mut page = self.page.lock().unwrap();
        page.flavor = self.flavor;
        page.doc = self.doc.clone();
        (page.anchor, page.scroll) = match view {
            View::Target(a) => (a.clone(), None),
            View::Scroll(pos) => (None, Some(pos.clone())),
            View::Keep => (None, None),
        };
    }

    /// Renders the current document and hands it to the page.
    fn push(&mut self, view: View) {
        self.push_content(view, true);
    }

    /// Hands the current document to the page; without `send_html` the page
    /// already has it and is only told where to show it.
    fn push_content(&mut self, view: View, send_html: bool) {
        if !self.ready {
            return;
        }
        let Some(path) = self.doc.clone() else {
            self.js(&format!("doqup.setFlavor({})", serde_json::to_string(&self.flavor).unwrap()));
            self.rendered = true;
            return;
        };
        let html = send_html.then(|| render::render_file(&path, self.flavor));
        let (keep, anchor, scroll) = match view {
            View::Keep => (true, None, None),
            View::Target(a) => (false, a, None),
            View::Scroll(pos) => (false, None, Some(pos)),
        };
        let payload = serde_json::json!({
            "html": html,
            "name": path.file_name().map(|n| n.to_string_lossy().into_owned()),
            "path": path.display().to_string(),
            "flavor": self.flavor,
            "keepScroll": keep,
            "anchor": anchor,
            "scrollTo": scroll,
            "nav": self.history.current().map(|e| e.id),
        });
        self.rendered = false;
        self.js(&format!("doqup.setContent({payload})"));
        self.sync_history();
    }

    /// Tells the page what back and forward can reach.
    fn sync_history(&self) {
        if !self.ready {
            return;
        }
        let list = |l: Vec<(usize, &history::Entry)>| {
            l.into_iter().map(|(i, e)| serde_json::json!({ "index": i, "label": e.label })).collect::<Vec<_>>()
        };
        let state = serde_json::json!({
            "back": list(self.history.back_list()),
            "forward": list(self.history.forward_list()),
        });
        self.js(&format!("doqup.setHistory({state})"));
    }

    fn go(&mut self, step: impl FnOnce(&mut History) -> Option<&history::Entry>) {
        if let Some(scroll) = step(&mut self.history).map(|e| e.scroll.clone()) {
            self.show_current(View::Scroll(scroll));
        }
    }

    fn set_flavor(&mut self, flavor: Flavor) {
        self.apply_flavor(flavor);
        self.push(View::Keep);
    }

    /// Sets the checkboxes, for the next render.
    fn apply_flavor(&mut self, flavor: Flavor) {
        self.flavor = flavor;
        self.menu.gfm.set_checked(flavor.gfm);
        self.menu.pandoc.set_checked(flavor.pandoc);
        self.menu.extra.set_checked(flavor.extra);
        self.settings.gfm = flavor.gfm;
        self.settings.pandoc = flavor.pandoc;
        self.settings.extra = flavor.extra;
        self.save_settings();
    }

    /// Opens the document in the chosen editor.
    fn edit(&self) {
        let (Some(path), Some(line)) = (&self.doc, &self.settings.editor) else { return };
        match editor::launch(line, path) {
            Ok(()) => self.toast(&format!("Opening {} in the editor", file_label(path)), false),
            Err(e) => self.toast(&format!("Cannot open the editor: {e}. Choose another in Edit → Preferences."), true),
        }
    }

    /// Shows the editor chooser: on first use of Edit md (`first`), whose OK
    /// also opens the document, or as Preferences.
    fn editor_dialog(&self, first: bool) {
        let state = serde_json::json!({
            "first": first,
            "suggestions": editor::suggestions(),
            "current": self.settings.editor,
        });
        self.js(&format!("doqup.showEditorDialog({state})"));
    }

    fn show_window(&mut self) {
        if !self.shown {
            self.shown = true;
            self.window.set_visible(true);
        }
    }

    fn set_dark(&mut self, dark: bool) {
        self.dark.store(dark, Ordering::Relaxed);
        self.menu.dark.set_checked(dark);
        self.window.set_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
        self.window.set_background_color(Some(background(dark)));
        menu::style_menu_bar(&self.window, dark);
        let _ = self.webview.set_background_color(background(dark));
        self.js(&format!("doqup.setTheme({dark})"));
        self.manager_theme(dark);
        self.finder_theme(dark);
        self.settings.dark = Some(dark);
        self.save_settings();
    }

    /// Notes the window size, unless maximized, so the next launch opens at
    /// the size the user chose.
    fn remember_size(&mut self) {
        if !self.window.is_maximized() && !self.window.is_minimized() {
            self.restored_size = self.window.inner_size().to_logical(self.window.scale_factor());
        }
    }

    fn save_settings(&mut self) {
        // A command line export is not a session: leave the settings alone.
        if self.batch {
            return;
        }
        self.settings.window = WindowState {
            width: self.restored_size.width,
            height: self.restored_size.height,
            maximized: self.window.is_maximized(),
            x: None,
            y: None,
        }
        .sane();
        (self.settings.manager_window, self.settings.manager_split) = self.manager_settings();
        self.settings.finder_window = self.finder_settings();
        if let Some(path) = Settings::path()
            && let Err(e) = self.settings.save_to(&path)
        {
            eprintln!("doqup: cannot save settings to {}: {e}", path.display());
        }
    }

    fn open_dialog(&mut self) {
        let dir = self.doc.as_ref().and_then(|d| d.parent()).map(Path::to_path_buf);
        if let Some(path) = dialogs::open_markdown(&self.window, dir.as_deref()) {
            self.leave(Leave::Open { path, find: None });
        }
    }

    fn export_dialog(&mut self) {
        let Some(doc) = &self.doc else {
            self.toast("Open a document first", true);
            return;
        };
        let name = doc.file_stem().map(|s| format!("{}.pdf", s.to_string_lossy())).unwrap_or("document.pdf".into());
        let dir = doc.parent().map(Path::to_path_buf);
        if let Some(mut path) = dialogs::save_pdf(&self.window, dir.as_deref(), &name) {
            if path.extension().is_none() {
                path.set_extension("pdf");
            }
            self.export(path);
        }
    }

    fn export(&mut self, path: PathBuf) {
        if self.exporting {
            self.toast("An export is already running", true);
            return;
        }
        if !self.rendered {
            self.pending_export = Some(path);
            return;
        }
        self.exporting = true;
        // Links to files of ours lead to the files themselves in the PDF.
        // On Linux, pdf::export asks for the links itself (pdf_links.rs).
        #[cfg(not(target_os = "linux"))]
        self.js("doqup.pdfLinks(false)");
        let proxy = self.proxy.clone();
        let target = path.clone();
        pdf::export(
            &self.webview,
            &self.window,
            &path,
            Box::new(move |result| {
                let _ = proxy.send_event(UserEvent::ExportDone(target, result));
            }),
        );
    }

    /// Opens the system's file browser at the document's folder.
    fn browse_location(&mut self) {
        let Some(doc) = self.doc.clone() else { return };
        if let Err(e) = reveal::reveal(&doc) {
            self.toast(&format!("Cannot open the file browser: {e}"), true);
        }
    }

    fn follow_link(&mut self, href: &str) {
        if let Some((path, anchor)) = serve::file_for_url(href) {
            if path.is_dir() {
                let _ = open::that_detached(&path);
            } else if is_markdown(&path) {
                self.visit(path, anchor);
            } else if path.exists() {
                if let Err(e) = open::that_detached(&path) {
                    self.toast(&format!("Cannot open {}: {e}", path.display()), true);
                }
            } else {
                self.toast(&format!("Not found: {}", path.display()), true);
            }
            return;
        }
        let scheme = href.split(':').next().unwrap_or("").to_ascii_lowercase();
        if matches!(scheme.as_str(), "http" | "https" | "mailto" | "ftp" | "tel" | "file")
            && let Err(e) = open::that_detached(href)
        {
            self.toast(&format!("Cannot open {href}: {e}"), true);
        }
    }

    /// Opens a link to a document, or to a section of this one, in another
    /// doqup. Other links open in a window of their own program anyway.
    fn open_in_new_window(&mut self, url: &str) {
        let target = serve::file_for_url(url);
        let (path, anchor) = match (target, &self.doc) {
            (Some((_, anchor)), Some(doc)) if serve::is_page_url(url) && anchor.is_some() => (doc.clone(), anchor),
            (Some((path, _)), _) if !path.exists() => {
                return self.toast(&format!("Not found: {}", path.display()), true);
            }
            (Some((path, anchor)), _) if is_markdown(&path) && path.is_file() => (path, anchor),
            _ => return self.follow_link(url),
        };
        if let Err(e) = new_window(&path, anchor.as_deref(), self.flavor) {
            self.toast(&format!("Cannot open a new window: {e}"), true);
        }
    }

    /// Reads `bookmarks.json`, reporting a file that cannot be read.
    fn load_bookmarks(&self) -> Option<Bookmarks> {
        let path = Bookmarks::path()?;
        match Bookmarks::load_from(&path) {
            Ok(b) => Some(b),
            Err(e) => {
                self.toast(&format!("Bookmarks: {e}"), true);
                None
            }
        }
    }

    /// Lists the bookmarks in the menu as they are in the file now.
    fn show_bookmarks(&mut self) {
        if self.batch {
            return;
        }
        let Some(path) = Bookmarks::path() else { return };
        let list = match Bookmarks::load_from(&path) {
            Ok(b) => b,
            // Keep the menu as it was until the file is fixed.
            Err(e) => return eprintln!("doqup: bookmarks: {e}"),
        };
        let homes = bookmarks::homes();
        let max = menu::bookmark_label_width(&self.window);
        let width = |text: &str| menu::text_width(&self.window, text);
        fn entries(items: &[bookmarks::Item], to_entry: &dyn Fn(&Bookmark) -> menu::Entry) -> Vec<menu::Entry> {
            items
                .iter()
                .map(|item| match item {
                    bookmarks::Item::Bookmark(b) => to_entry(b),
                    bookmarks::Item::Folder(f) => {
                        menu::Entry::Folder { id: f.id, name: f.folder.clone(), items: entries(&f.items, to_entry) }
                    }
                })
                .collect()
        }
        let to_entry = |b: &Bookmark| {
            let label = bookmarks::label(&b.current.file, &homes);
            let mark = if b.track { menu::TRACKED_MARK } else { "" };
            let label = format!("{mark}{}", bookmarks::fit(&label, max - width(menu::TRACKED_MARK), width));
            menu::Entry::Bookmark { id: b.id, label }
        };
        let mut items = entries(&list.bookmarks, &to_entry);
        // Folder names fit as bookmark names do.
        fn fit_folders(items: &mut [menu::Entry], fit: &dyn Fn(&str) -> String) {
            for item in items {
                if let menu::Entry::Folder { name, items, .. } = item {
                    *name = fit(name);
                    fit_folders(items, fit);
                }
            }
        }
        fit_folders(&mut items, &|name| bookmarks::fit_end(name, max, width));
        self.menu.set_bookmarks(&self.window, &items);
    }

    /// The browsing state now, as a bookmark.
    fn bookmark_now(&self) -> Option<Bookmark> {
        let (entries, index) = self.history.steps();
        let step = |e: &history::Entry| Step {
            file: e.path.clone(),
            anchor: e.anchor.clone(),
            label: e.label.clone(),
            scroll: e.scroll.clone(),
            ..Default::default()
        };
        Some(Bookmark {
            current: step(entries.get(index)?),
            back: entries[..index].iter().map(step).collect(),
            forward: entries[index + 1..].iter().map(step).collect(),
            gfm: self.flavor.gfm,
            pandoc: self.flavor.pandoc,
            extra: self.flavor.extra,
            zoom: self.zoom,
            ..Default::default()
        })
    }

    /// Asks the page exactly where it is scrolled to, then acts on `req`
    /// (see `captured`).
    fn capture(&mut self, req: Capture, control_flow: &mut ControlFlow) {
        if self.history.current().is_none() && !matches!(req, Capture::Close) {
            return self.toast("Open a document to bookmark first", false);
        }
        if self.ready {
            self.js(&format!("doqup.capture({})", serde_json::to_string(&req).unwrap()));
        } else {
            self.captured(req, control_flow);
        }
    }

    /// Acts on a capture once the current step has its exact position.
    fn captured(&mut self, req: Capture, control_flow: &mut ControlFlow) {
        match req {
            Capture::Add { track, folder } => self.save_bookmark(None, track, folder),
            Capture::Update { id, track } => self.save_bookmark(Some(id), track, None),
            Capture::Close => self.close_now(control_flow),
            Capture::Leave => self.leave_now(),
        }
    }

    /// Adds a bookmark of the browsing state now, or with `id` puts it in
    /// that one's place. `track`: keep it up to date from now on. `folder`:
    /// where a new one goes, else the top level.
    fn save_bookmark(&mut self, id: Option<u64>, track: bool, folder: Option<u64>) {
        let (Some(mut bookmark), Some(path)) = (self.bookmark_now(), Bookmarks::path()) else { return };
        // Tracking moves to this one: the other keeps where it got to.
        if track && self.tracking.is_some() && self.tracking != id {
            self.save_tracked();
        }
        let Some(mut list) = self.load_bookmarks() else { return };
        bookmark.track = track;
        let name = bookmarks::label(&bookmark.current.file, &bookmarks::homes());
        let mut name = format!("{}{}", name.fixed, name.path);
        if let Some((_, path)) = folder.and_then(|f| list.folders().into_iter().find(|(id, _)| *id == f)) {
            name = format!("{name} in {}", path.join(" / "));
        }
        let id = match id {
            None if folder.is_some_and(|f| !list.folders().iter().any(|(id, _)| *id == f)) => {
                return self.toast("That folder is gone", true);
            }
            None => list.add_to(bookmark, folder),
            Some(id) if list.update(id, bookmark) => id,
            Some(_) => return self.toast("That bookmark is gone", true),
        };
        let done = if track {
            self.tracking = Some(id);
            format!("Tracking {name}")
        } else {
            // Update without Track ends tracking.
            if self.tracking == Some(id) {
                self.tracking = None;
            }
            format!("Bookmarked {name}")
        };
        match list.save_to(&path) {
            Ok(()) => self.toast(&done, false),
            Err(e) => self.toast(&format!("Cannot save bookmarks to {}: {e}", path.display()), true),
        }
        self.show_bookmarks();
    }

    fn delete_bookmark(&mut self, id: u64) {
        let Some(path) = Bookmarks::path() else { return };
        let Some(mut list) = self.load_bookmarks() else { return };
        let Some(gone) = list.delete(id) else { return self.toast("That bookmark is gone", true) };
        if self.tracking == Some(id) {
            self.tracking = None;
        }
        let name = bookmarks::label(&gone.current.file, &bookmarks::homes());
        match list.save_to(&path) {
            Ok(()) => self.toast(&format!("Deleted the bookmark of {}{}", name.fixed, name.path), false),
            Err(e) => self.toast(&format!("Cannot save bookmarks to {}: {e}", path.display()), true),
        }
        self.show_bookmarks();
    }

    /// Writes the browsing state now into the tracked bookmark in use. It
    /// stops being tracked here if it is gone or no longer tracked (Update
    /// or Delete in another doqup).
    fn save_tracked(&mut self) {
        self.track_pending = false;
        let (Some(id), Some(path)) = (self.tracking, Bookmarks::path()) else { return };
        let Some(mut bookmark) = self.bookmark_now() else { return };
        let mut list = match Bookmarks::load_from(&path) {
            Ok(list) => list,
            Err(e) => return eprintln!("doqup: bookmarks: {e}"),
        };
        if !list.get(id).is_some_and(|b| b.track) {
            self.tracking = None;
            return;
        }
        bookmark.track = true;
        list.update(id, bookmark);
        if let Err(e) = list.save_to(&path) {
            eprintln!("doqup: cannot save bookmarks to {}: {e}", path.display());
        }
    }

    /// Switches to other content. With a tracked bookmark in use, that is
    /// once the page has said exactly where it is (or a moment has passed)
    /// and the bookmark is saved. The latest request wins.
    fn leave(&mut self, to: Leave) {
        self.leaving = Some(to);
        if self.tracking.is_none() || !self.ready {
            return self.leave_now();
        }
        self.leave_id += 1;
        self.js(&format!("doqup.capture({})", serde_json::to_string(&Capture::Leave).unwrap()));
        let (id, proxy) = (self.leave_id, self.proxy.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            let _ = proxy.send_event(UserEvent::LeaveNow(id));
        });
    }

    fn leave_now(&mut self) {
        let Some(to) = self.leaving.take() else { return };
        // The manager opens the bookmark in use where it shows it to be,
        // which may just have been set there.
        let reopened = matches!(to, Leave::Bookmark { id, manager: true } if self.tracking == Some(id));
        if !reopened {
            self.save_tracked();
        }
        match to {
            Leave::Open { path, find } => {
                self.tracking = None;
                if find.is_some() {
                    self.pending_find = find;
                }
                self.visit(path, None);
                self.manager_state(None, false);
            }
            // Tracking changes only if the bookmark can be opened.
            Leave::Bookmark { id, manager } => {
                let opened = self.open_bookmark(id);
                if manager {
                    self.manager_opened(opened);
                }
            }
        }
    }

    /// Closes the window: with a tracked bookmark in use, once the page has
    /// said exactly where it is (or a moment has passed), so that the
    /// bookmark keeps the reading position.
    fn close(&mut self, control_flow: &mut ControlFlow) {
        if self.tracking.is_none() || !self.ready || self.batch {
            return self.close_now(control_flow);
        }
        if !self.closing {
            self.closing = true;
            self.capture(Capture::Close, control_flow);
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                let _ = proxy.send_event(UserEvent::CloseNow);
            });
        }
    }

    fn close_now(&mut self, control_flow: &mut ControlFlow) {
        self.save_tracked();
        self.tracking = None;
        self.save_settings();
        *control_flow = ControlFlow::Exit;
    }

    /// Returns to a bookmark's browsing state: its checkboxes, zoom, back
    /// and forward history, document and scroll position. A tracked one is
    /// tracked again from here. Any problem is shown and gives false. Called
    /// by way of `leave`, which saves the tracked bookmark in use first.
    fn open_bookmark(&mut self, id: u64) -> bool {
        let Some(list) = self.load_bookmarks() else { return false };
        let Some(bm) = list.get(id) else {
            self.toast("That bookmark is gone", true);
            return false;
        };
        let file = std::path::absolute(&bm.current.file).unwrap_or(bm.current.file.clone());
        if !file.is_file() {
            self.toast(&format!("Not found: {}", file.display()), true);
            return false;
        }
        let rerender = bm.flavor() != self.flavor;
        if rerender {
            self.apply_flavor(bm.flavor());
        }
        self.set_zoom(bm.zoom());
        let steps = bm.back.iter().chain(std::iter::once(&bm.current)).chain(&bm.forward).map(|s| {
            let path = std::path::absolute(&s.file).unwrap_or(s.file.clone());
            let label = if s.label.is_empty() { step_label(&path, s.anchor.as_deref()) } else { s.label.clone() };
            (path, s.anchor.clone(), label, s.scroll.clone())
        });
        self.history.replace(steps.collect(), bm.back.len());
        if rerender {
            // Not the document on show, so it is rendered again.
            self.doc = None;
        }
        self.tracking = bm.track.then_some(id);
        self.show_current(View::Scroll(bm.current.scroll.clone()));
        // It already holds this state.
        self.track_pending = false;
        // Which bookmark is in use.
        self.manager_state(None, false);
        true
    }

    /// Opens the user guide built into doqup (`using_doqup.md`), as a file
    /// in doqup's cache folder, so it reads like any other document.
    fn open_guide(&mut self) {
        const GUIDE: &str = include_str!("../using_doqup.md");
        let dir = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("doqup");
        let path = dir.join("using_doqup.md");
        // Written again only if this doqup's guide differs.
        if std::fs::read_to_string(&path).ok().as_deref() != Some(GUIDE)
            && let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, GUIDE))
        {
            return self.toast(&format!("Cannot open the guide: {e}"), true);
        }
        self.leave(Leave::Open { path, find: None });
    }

    fn zoom(&mut self, factor: Option<f64>) {
        self.set_zoom(match factor {
            Some(f) => (self.zoom * f).clamp(0.3, 4.0),
            None => 1.0,
        });
    }

    /// Zooms the document only: the toolbar and the find bar keep their size.
    fn set_zoom(&mut self, zoom: f64) {
        self.zoom = zoom;
        self.page.lock().unwrap().zoom = zoom;
        if self.ready {
            self.js(&format!("doqup.setZoom({zoom})"));
        }
    }

    fn command(&mut self, cmd: &str, control_flow: &mut ControlFlow) {
        let id = |prefix: &str| cmd.strip_prefix(prefix).and_then(|id| id.parse::<u64>().ok());
        if let Some(id) = id(menu::BOOKMARK_OPEN) {
            return self.leave(Leave::Bookmark { id, manager: false });
        } else if let Some(id) = id(menu::BOOKMARK_UPDATE) {
            return self.capture(Capture::Update { id, track: false }, control_flow);
        } else if let Some(id) = id(menu::BOOKMARK_UPDATE_TRACK) {
            return self.capture(Capture::Update { id, track: true }, control_flow);
        } else if let Some(id) = id(menu::BOOKMARK_ADD_IN) {
            return self.capture(Capture::Add { track: false, folder: Some(id) }, control_flow);
        } else if let Some(id) = id(menu::BOOKMARK_ADD_TRACK_IN) {
            return self.capture(Capture::Add { track: true, folder: Some(id) }, control_flow);
        } else if let Some(id) = id(menu::BOOKMARK_DELETE) {
            return self.delete_bookmark(id);
        }
        match cmd {
            menu::BOOKMARK_ADD => self.capture(Capture::Add { track: false, folder: None }, control_flow),
            menu::BOOKMARK_ADD_TRACK => self.capture(Capture::Add { track: true, folder: None }, control_flow),
            menu::OPEN => self.open_dialog(),
            menu::RELOAD => self.push(View::Keep),
            menu::EDIT => {
                if self.doc.is_none() {
                    self.toast("Open a Markdown file to edit first", false);
                } else if self.settings.editor.is_some() {
                    self.edit();
                } else {
                    self.editor_dialog(true);
                }
            }
            menu::PREFERENCES => self.editor_dialog(false),
            menu::FIND => {
                if self.ready {
                    self.js("doqup.openFind()");
                }
            }
            #[cfg(target_os = "linux")]
            menu::ABOUT => about::show(&self.window),
            menu::GUIDE => self.open_guide(),
            menu::PRINT => {
                if let Err(e) = pdf::print(&self.webview, &self.window) {
                    self.toast(&format!("Cannot print: {e}"), true);
                }
            }
            menu::EXPORT_PDF => self.export_dialog(),
            menu::QUIT => self.close(control_flow),
            menu::GFM => {
                let f = Flavor { gfm: self.menu.gfm.is_checked(), ..self.flavor };
                self.set_flavor(f);
            }
            menu::PANDOC => {
                let f = Flavor { pandoc: self.menu.pandoc.is_checked(), ..self.flavor };
                self.set_flavor(f);
            }
            menu::EXTRA => {
                let f = Flavor { extra: self.menu.extra.is_checked(), ..self.flavor };
                self.set_flavor(f);
            }
            menu::DARK => self.set_dark(self.menu.dark.is_checked()),
            menu::ZOOM_IN => self.zoom(Some(1.1)),
            menu::ZOOM_OUT => self.zoom(Some(1.0 / 1.1)),
            menu::ZOOM_RESET => self.zoom(None),
            _ => {}
        }
    }

    fn ipc(&mut self, msg: &str, control_flow: &mut ControlFlow) {
        let msg: Ipc = match serde_json::from_str(msg) {
            Ok(m) => m,
            Err(e) => return eprintln!("doqup: bad message from page: {e}: {msg}"),
        };
        match msg {
            Ipc::Ready { prefilled } => {
                self.ready = true;
                // In case it changed while the page loaded (the page ignores no change).
                self.js(&format!("doqup.setZoom({})", self.zoom));
                let view = self.pending_view.take().unwrap_or(View::Target(None));
                if !self.find_text.is_empty() {
                    self.js(&format!("doqup.setFindText({})", serde_json::to_string(&self.find_text).unwrap()));
                }
                self.push_content(view, !prefilled);
                self.show_window();
            }
            Ipc::Rendered => {
                if let Some(req) = self.pending_find.take() {
                    self.js(&format!("doqup.findAt({req})"));
                }
                self.rendered = true;
                if let Some(path) = self.pending_export.take() {
                    self.export(path);
                }
            }
            Ipc::Flavor { gfm, pandoc, extra } => self.set_flavor(Flavor { gfm, pandoc, extra }),
            Ipc::Link { href } => self.follow_link(&href),
            Ipc::Anchor { anchor, heading } => {
                if let Some(path) = self.doc.clone() {
                    let label = format!("{} › {}", file_label(&path), heading_label(&heading, &anchor));
                    let id = self.history.visit(path, Some(anchor), label);
                    self.js(&format!("doqup.setNav({id})"));
                    self.sync_history();
                }
            }
            Ipc::Label { nav, heading } => {
                if let Some(e) = self.history.current()
                    && e.id == nav
                    && let Some(anchor) = e.anchor.clone()
                {
                    let label = format!("{} › {}", file_label(&e.path), heading_label(&heading, &anchor));
                    self.history.set_label(nav, label);
                    self.sync_history();
                }
            }
            Ipc::Scroll { nav, pos } => {
                self.history.set_scroll(nav, pos);
                // The new document's first report: where it was put.
                if self.track_pending && self.history.current().is_some_and(|e| e.id == nav) {
                    self.save_tracked();
                }
            }
            Ipc::Bookmark { req, nav, pos } => {
                if let Some(nav) = nav {
                    self.history.set_scroll(nav, pos);
                }
                self.captured(req, control_flow);
            }
            Ipc::BookmarkAdd => self.command(menu::BOOKMARK_ADD, control_flow),
            Ipc::Back => self.go(History::back),
            Ipc::Forward => self.go(History::forward),
            Ipc::GoTo { index } => self.go(|h| h.go_to(index)),
            Ipc::Open => self.command(menu::OPEN, control_flow),
            Ipc::Reload => self.command(menu::RELOAD, control_flow),
            Ipc::Edit => self.command(menu::EDIT, control_flow),
            Ipc::BrowseLocation => self.browse_location(),
            Ipc::Preferences => self.command(menu::PREFERENCES, control_flow),
            Ipc::Find => self.command(menu::FIND, control_flow),
            // Opening a window needs the event loop: round by the menu's way.
            Ipc::FindRepo => {
                if self.find_repo_root().is_some() {
                    let id = muda::MenuId(menu::FIND_REPO.into());
                    let _ = self.proxy.send_event(UserEvent::Menu(muda::MenuEvent { id }));
                }
            }
            Ipc::FindText { text } => self.find_text = text,
            Ipc::SetEditor { command, launch } => {
                let command = command.trim().to_string();
                if command.is_empty() {
                    return;
                }
                self.settings.editor = Some(command);
                self.save_settings();
                if launch {
                    self.edit();
                }
            }
            Ipc::Print => self.command(menu::PRINT, control_flow),
            Ipc::ExportPdf => self.command(menu::EXPORT_PDF, control_flow),
            Ipc::Quit => self.command(menu::QUIT, control_flow),
            Ipc::ZoomIn => self.command(menu::ZOOM_IN, control_flow),
            Ipc::ZoomOut => self.command(menu::ZOOM_OUT, control_flow),
            Ipc::ZoomReset => self.command(menu::ZOOM_RESET, control_flow),
        }
    }

    fn export_done(&mut self, path: PathBuf, result: Result<(), String>, control_flow: &mut ControlFlow) {
        self.exporting = false;
        self.js("doqup.pdfDone()");
        match (&result, self.batch) {
            (Ok(()), true) => println!("{}", path.display()),
            (Ok(()), false) => self.toast(&format!("Saved {}", path.display()), false),
            (Err(e), true) => eprintln!("doqup: PDF export failed: {e}"),
            (Err(e), false) => self.toast(&format!("PDF export failed: {e}"), true),
        }
        if self.batch {
            if result.is_err() {
                std::process::exit(1);
            }
            *control_flow = ControlFlow::Exit;
        }
    }
}

/// Linux web view settings.
///
/// * Smooth scrolling off: WebKitGTK animates every scroll with an
///   ease-in-out curve that restarts on each event, so scrolling starts
///   slowly, surges, and carries on after the input stops. (The page script
///   also takes over wheel scrolling on Linux; this covers the keyboard.)
/// * GPU compositing off: with it on, long documents lose their content
///   while scrolling (tiles flicker out until little but borders is left),
///   seen with WebKitGTK 2.52 on AMD graphics. A document page gains nothing
///   from the GPU. This is what `WEBKIT_DISABLE_COMPOSITING_MODE=1` does, but
///   kept to doqup's own view rather than inherited by programs it opens.
#[cfg(target_os = "linux")]
fn configure_webview(webview: &WebView) {
    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
    use wry::WebViewExtUnix;
    if let Some(settings) = WebViewExt::settings(&webview.webview()) {
        settings.set_enable_smooth_scrolling(false);
        settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
    }
}

/// Whether the system asks for a dark appearance. tao asks the desktop
/// portal (GNOME, KDE, macOS, Windows); desktops such as Xfce signal it only
/// through the GTK theme, so on Linux a dark theme name counts too.
fn system_dark(window: &Window) -> bool {
    window.theme() == Theme::Dark || gtk_theme_is_dark()
}

#[cfg(target_os = "linux")]
fn gtk_theme_is_dark() -> bool {
    use gtk::prelude::*;
    gtk::Settings::default().is_some_and(|settings| {
        settings.is_gtk_application_prefer_dark_theme()
            || settings.gtk_theme_name().is_some_and(|name| name.to_ascii_lowercase().contains("dark"))
    })
}

#[cfg(not(target_os = "linux"))]
fn gtk_theme_is_dark() -> bool {
    false
}

/// Polls the open document's modification time and reports changes, so the
/// view follows edits made in another program.
fn spawn_watcher(watched: Arc<Mutex<Option<PathBuf>>>, proxy: EventLoopProxy<UserEvent>) {
    std::thread::spawn(move || {
        let stamp =
            |p: &Path| std::fs::metadata(p).ok().map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        let mut last: Option<(PathBuf, Option<(SystemTime, u64)>)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let Some(path) = watched.lock().unwrap().clone() else { continue };
            let now = stamp(&path);
            match &mut last {
                Some((p, s)) if *p == path => {
                    // A missing file is mid-save (write to temp, rename): wait.
                    if now.is_some() && now != *s {
                        *s = now;
                        if proxy.send_event(UserEvent::FileChanged).is_err() {
                            return;
                        }
                    }
                }
                _ => last = Some((path, now)),
            }
        }
    });
}

/// Reports changes to `bookmarks.json`, so that each doqup's menu lists
/// the bookmarks made in any of them.
fn spawn_bookmark_watcher(proxy: EventLoopProxy<UserEvent>) {
    let Some(path) = Bookmarks::path() else { return };
    std::thread::spawn(move || {
        let stamp = || std::fs::metadata(&path).ok().map(|m| (m.modified().ok(), m.len()));
        let mut last = stamp();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let now = stamp();
            if now != last {
                last = now;
                if proxy.send_event(UserEvent::BookmarksChanged).is_err() {
                    return;
                }
            }
        }
    });
}

/// Release builds on Windows have no console of their own; borrow the one the
/// program was started from so `--help` and `--pdf` can report.
#[cfg(all(target_os = "windows", not(debug_assertions)))]
fn attach_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn main() {
    #[cfg(all(target_os = "windows", not(debug_assertions)))]
    attach_console();
    let cli = match parse_args() {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("doqup: {e}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let batch = cli.pdf.is_some();
    let settings = Settings::path().map(|p| Settings::load_from(&p)).unwrap_or_default();
    let flavor = Flavor {
        gfm: settings.gfm && !cli.no_gfm,
        pandoc: settings.pandoc && !cli.no_pandoc,
        extra: settings.extra && !cli.no_extra,
    };
    let saved_window = settings.window.and_then(WindowState::sane);
    let size = saved_window.map(|w| LogicalSize::new(w.width, w.height)).unwrap_or(LogicalSize::new(980.0, 860.0));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    icon::set_app_icon();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("doqup")
        .with_inner_size(size)
        .with_min_inner_size(LogicalSize::new(settings::MIN_WIDTH, settings::MIN_HEIGHT))
        .with_maximized(!batch && saved_window.is_some_and(|w| w.maximized))
        .with_window_icon(icon::window_icon())
        // Shown once the page is ready (App::show_window).
        .with_visible(false)
        .build(&event_loop)
        .expect("cannot create window");

    // An explicit choice wins; otherwise follow the system.
    let dark = settings.dark.unwrap_or_else(|| system_dark(&window));
    if let Some(d) = settings.dark {
        window.set_theme(Some(if d { Theme::Dark } else { Theme::Light }));
    }
    window.set_background_color(Some(background(dark)));
    menu::style_menu_bar(&window, dark);
    let dark = Arc::new(AtomicBool::new(dark));

    let app_menu = AppMenu::new(flavor, dark.load(Ordering::Relaxed));
    if !batch {
        app_menu.attach(&window);
    }
    {
        let proxy = Mutex::new(proxy.clone());
        let handler: Arc<dyn Fn(muda::MenuEvent) + Send + Sync> = Arc::new(move |e: muda::MenuEvent| {
            let _ = proxy.lock().unwrap().send_event(UserEvent::Menu(e));
        });
        menu::clicks::set_handler(handler.clone());
        muda::MenuEvent::set_event_handler(Some(handler));
    }

    let start_url = match &cli.file {
        Some(f) => {
            let abs = std::path::absolute(f).unwrap_or(f.clone());
            serve::dir_url(abs.parent().unwrap_or(Path::new("/")))
        }
        None => format!("{}/", serve::ORIGIN),
    };

    let syntax_css: Arc<[u8]> = highlight::css().into_bytes().into();
    let start_doc = cli.file.as_ref().map(|f| std::path::absolute(f).unwrap_or(f.clone()));
    let page = Arc::new(Mutex::new(PageState {
        flavor,
        zoom: 1.0,
        doc: start_doc,
        anchor: cli.section.clone(),
        ..Default::default()
    }));
    let serve_page = page.clone();
    let serve_dark = dark.clone();
    let ipc_proxy = proxy.clone();
    let nav_proxy = proxy.clone();
    let window_proxy = proxy.clone();
    let drop_proxy = proxy.clone();
    let builder = WebViewBuilder::new()
        .with_custom_protocol(serve::SCHEME.into(), move |_id, req| {
            serve::respond(&req, &syntax_css, |dir| {
                let state = serve_page.lock().unwrap();
                // Only the page of the document's own folder gets it.
                let doc = state.doc.as_ref().filter(|d| dir.is_some() && d.parent() == dir).map(|d| serve::PageDoc {
                    path: d.clone(),
                    html: render::render_file(d, state.flavor),
                    anchor: state.anchor.clone(),
                    scroll: state.scroll.clone(),
                });
                serve::Page { dark: serve_dark.load(Ordering::Relaxed), flavor: state.flavor, zoom: state.zoom, doc }
            })
        })
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.into_body()));
        })
        .with_navigation_handler(move |url| {
            if serve::is_page_url(&url) || url.starts_with("about:") {
                true
            } else {
                let _ = nav_proxy.send_event(UserEvent::Navigate(url));
                false
            }
        })
        .with_new_window_req_handler(move |url, _features| {
            // doqup opens the window itself, with its own menu and toolbar.
            let _ = window_proxy.send_event(UserEvent::NewWindow(url));
            wry::NewWindowResponse::Deny
        })
        .with_drag_drop_handler(move |event| {
            if let DragDropEvent::Drop { paths, .. } = event
                && let Some(p) = paths.into_iter().next()
            {
                let _ = drop_proxy.send_event(UserEvent::Dropped(p));
            }
            true
        })
        .with_background_color(background(dark.load(Ordering::Relaxed)))
        .with_devtools(cfg!(debug_assertions))
        .with_clipboard(true);
    // "Save Image As" of an image from the web downloads it: ask where to.
    // WebView2 asks by itself, as long as no handler is set.
    #[cfg(not(target_os = "windows"))]
    let builder = {
        #[cfg(target_os = "linux")]
        let parent = {
            use tao::platform::unix::WindowExtUnix;
            window.gtk_window().clone()
        };
        // Where each download goes, by its address: none if it was refused.
        let chosen =
            std::rc::Rc::new(std::cell::RefCell::new(std::collections::HashMap::<String, Option<PathBuf>>::new()));
        let chosen_done = chosen.clone();
        let saved_proxy = proxy.clone();
        builder
            .with_download_started_handler(move |url, destination| {
                let name = context_menu::image_name(&url);
                #[cfg(target_os = "linux")]
                let path = context_menu::ask_where(&parent, &name);
                #[cfg(target_os = "macos")]
                let path = context_menu::ask_where(&name);
                if let Some(path) = &path {
                    *destination = path.clone();
                }
                let accepted = path.is_some();
                chosen.borrow_mut().insert(url, path);
                accepted
            })
            .with_download_completed_handler(move |url, _path, success| {
                // The path is unknown on macOS, so it comes from the choice.
                if let Some(Some(path)) = chosen_done.borrow_mut().remove(&url) {
                    let text = if success { "Saved" } else { "Cannot save" };
                    let _ = saved_proxy.send_event(UserEvent::Toast(format!("{text} {}", path.display()), !success));
                }
            })
    };

    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("tao window has no vbox"))
    };
    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window);
    let webview = webview.expect("cannot create web view");
    #[cfg(target_os = "linux")]
    configure_webview(&webview);
    let toast_proxy = proxy.clone();
    context_menu::adjust(&webview, move |text, error| {
        let _ = toast_proxy.send_event(UserEvent::Toast(text, error));
    });
    // Load only now: some settings (compositing) break input if they change
    // after a page has started loading.
    webview.load_url(&start_url).expect("cannot load page");

    let watched = Arc::new(Mutex::new(None));
    spawn_watcher(watched.clone(), proxy.clone());

    let mut app = App {
        window,
        webview,
        menu: std::mem::ManuallyDrop::new(app_menu),
        proxy,
        flavor,
        doc: None,
        watched,
        ready: false,
        rendered: false,
        pending_export: None,
        exporting: false,
        batch,
        zoom: 1.0,
        dark,
        settings,
        restored_size: size,
        history: History::default(),
        pending_view: None,
        page,
        shown: batch,
        tracking: None,
        track_pending: false,
        leaving: None,
        leave_id: 0,
        closing: false,
        manager: None,
        finder: None,
        finder_search: 0,
        find_text: String::new(),
        repo_query: String::new(),
        dirs_query: String::new(),
        start_dir: finder::start_dir(),
        pending_find: None,
    };
    if !batch {
        // In case the page never reports ready, show the window anyway.
        let proxy = app.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let _ = proxy.send_event(UserEvent::ShowWindow);
        });
    }
    if let Some(file) = cli.file {
        let file = std::path::absolute(&file).unwrap_or(file);
        if batch && !file.is_file() {
            eprintln!("doqup: cannot read {}", file.display());
            std::process::exit(1);
        }
        // The page is already loading this document's folder.
        app.history.visit(file.clone(), cli.section.clone(), step_label(&file, cli.section.as_deref()));
        app.doc = Some(file.clone());
        *app.watched.lock().unwrap() = Some(file);
        app.pending_view = Some(View::Target(cli.section));
        app.set_title();
    }
    if !batch {
        app.show_bookmarks();
        app.update_find_repo();
        spawn_bookmark_watcher(app.proxy.clone());
    }
    if let Some(out) = cli.pdf {
        app.pending_export = Some(std::path::absolute(&out).unwrap_or(out));
    }

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            // The Bookmark Manager's window: closing it closes only it.
            Event::WindowEvent { window_id, event, .. } if Some(window_id) == app.manager_id() => match event {
                WindowEvent::CloseRequested => app.close_manager(),
                WindowEvent::Resized(_) => app.manager_resized(),
                _ => {}
            },
            Event::UserEvent(UserEvent::Menu(e)) if e.id.0 == menu::BOOKMARK_MANAGER => app.open_manager(target),
            Event::UserEvent(UserEvent::ManagerIpc(msg)) => app.manager_ipc(&msg),
            // The Find in Repo window: closing it closes only it.
            Event::WindowEvent { window_id, event, .. } if Some(window_id) == app.finder_id() => match event {
                WindowEvent::CloseRequested => app.close_finder(),
                WindowEvent::Resized(_) | WindowEvent::Moved(_) => app.finder_resized(),
                _ => {}
            },
            Event::UserEvent(UserEvent::Menu(e)) if e.id.0 == menu::FIND_REPO => {
                app.open_finder(target, finder::Mode::Repo)
            }
            Event::UserEvent(UserEvent::Menu(e)) if e.id.0 == menu::FIND_DIRS => {
                app.open_finder(target, finder::Mode::Dirs)
            }
            Event::UserEvent(UserEvent::FinderIpc(msg)) => app.finder_ipc(&msg),
            Event::UserEvent(UserEvent::FinderResults(id, results)) => app.finder_results(id, results),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.close(control_flow),
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => app.remember_size(),
            // Every way out (menu Quit, macOS ⌘Q) ends here.
            // An exit that could not wait for the page (macOS ⌘Q) saves the
            // tracked bookmark with the position last reported.
            Event::LoopDestroyed => {
                app.save_tracked();
                app.save_settings();
            }
            // macOS: a file opened from Finder ("Open With", double click).
            Event::Opened { urls } => {
                if let Some(path) = urls.iter().find_map(|u| u.to_file_path().ok()) {
                    app.leave(Leave::Open { path, find: None });
                }
            }
            Event::UserEvent(UserEvent::Menu(e)) => app.command(e.id.0.as_str(), control_flow),
            Event::UserEvent(UserEvent::Ipc(msg)) => app.ipc(&msg, control_flow),
            Event::UserEvent(UserEvent::Navigate(url)) => app.follow_link(&url),
            Event::UserEvent(UserEvent::NewWindow(url)) => app.open_in_new_window(&url),
            Event::UserEvent(UserEvent::FileChanged) => app.push(View::Keep),
            Event::UserEvent(UserEvent::BookmarksChanged) => {
                app.show_bookmarks();
                app.manager_state(None, false);
            }
            Event::UserEvent(UserEvent::ShowWindow) => app.show_window(),
            Event::UserEvent(UserEvent::CloseNow) => app.close_now(control_flow),
            Event::UserEvent(UserEvent::LeaveNow(id)) if id == app.leave_id => app.leave_now(),
            Event::UserEvent(UserEvent::Dropped(path)) => app.leave(Leave::Open { path, find: None }),
            Event::UserEvent(UserEvent::ExportDone(path, result)) => app.export_done(path, result, control_flow),
            Event::UserEvent(UserEvent::Toast(text, error)) => app.toast(&text, error),
            _ => {}
        }
    });
}
