//! Find in Repo and Find in Directories: a window of its own that searches
//! Markdown files and lists the matching lines. Find in Repo searches the
//! git repository holding the document (or, with none open, the current
//! folder); Find in Directories, the document's folder and all below it (or,
//! with none open, the folder doqup started in). The folder can be changed
//! in the window. Choosing a line opens its file in the main window, at that
//! match. The search itself is in `search.rs`; the page is `assets/finder.*`.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::Deserialize;
use serde_json::json;
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::EventLoopWindowTarget;
use tao::window::{Theme, Window, WindowBuilder, WindowId};
use wry::{WebView, WebViewBuilder};

use crate::search::{self, Query};
use crate::settings::{Settings, WindowState};
use crate::{App, Leave, UserEvent, background};

const HTML: &str = include_str!("../assets/finder.html");
const CSS: &str = include_str!("../assets/finder.css");
const JS: &str = include_str!("../assets/finder.js");

const MIN_WIDTH: f64 = 420.0;
const MIN_HEIGHT: f64 = 300.0;

/// What the window searches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// The git repository at `root`, leaving out what git ignores. A
    /// folder within one: that part of it; a folder in none: all of it.
    Repo,
    /// The folder `root` and all below it.
    Dirs,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Repo => "Find in Repo",
            Mode::Dirs => "Find in Directories",
        }
    }
}

pub struct Finder {
    // Dropped before the window that holds it.
    webview: WebView,
    window: Window,
    mode: Mode,
    /// The repository, or the top folder, searched.
    root: PathBuf,
    /// Its size when last neither maximized nor minimized, in logical pixels.
    size: LogicalSize<f64>,
    /// Where it was then (the top left of its frame), if the system says.
    pos: Option<PhysicalPosition<i32>>,
}

/// Messages from the page.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Msg {
    Search {
        query: String,
    },
    /// Show match `occurrence` (counted from 0) of `query` in `path`.
    Open {
        path: PathBuf,
        query: String,
        occurrence: usize,
    },
    /// Search from the folder typed in.
    SetRoot {
        path: String,
    },
    /// Choose the folder to search from, starting at `path`.
    Browse {
        path: String,
    },
}

/// The window's size in the settings file now, else `fallback`'s.
fn saved_size(fallback: &Settings) -> Option<WindowState> {
    Settings::path().map(|p| Settings::load_from(&p)).and_then(|s| s.finder_window).or(fallback.finder_window)
}

/// A name for the folder `root`: its own.
fn repo_name(root: &Path) -> String {
    root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.display().to_string())
}

fn title(mode: Mode, root: &Path) -> String {
    format!("{}: {} — doqup", mode.name(), repo_name(root))
}

/// What the page is told of where it searches; with `query`, what to
/// search for there.
fn state(mode: Mode, root: &Path, query: Option<&str>) -> serde_json::Value {
    let mut state = json!({
        "mode": if mode == Mode::Repo { "repo" } else { "dirs" },
        "root": root.display().to_string(),
        "name": repo_name(root),
    });
    if mode == Mode::Repo {
        let top = search::repo_root(root);
        state["repo"] = json!(top.as_deref().map(repo_name));
        state["top"] = json!(top.as_deref() == Some(root));
    }
    if let Some(q) = query {
        state["query"] = json!(q);
    }
    state
}

/// A folder typed in: `~` is the home folder; otherwise a full path.
fn typed_dir(text: &str) -> Result<PathBuf, String> {
    let text = text.trim().trim_matches(|c| c == '"' || c == '\'');
    if text.is_empty() {
        return Err("Type the folder to search, or choose one with Browse".into());
    }
    let path = match text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")).or((text == "~").then_some("")) {
        Some(rest) => dirs::home_dir().ok_or("There is no home folder to start ~ from")?.join(rest),
        None => PathBuf::from(text),
    };
    if !path.is_absolute() {
        return Err(format!("“{text}” is not a full path: start it from the top of the disk, or with ~/"));
    }
    if !path.is_dir() {
        return Err(format!("There is no folder at {}", path.display()));
    }
    Ok(path)
}

/// The folder doqup started in: where to search with no document open. Not
/// when that is the folder of doqup's own program (started from a file
/// manager or a desktop launcher, say): then the home folder.
pub(crate) fn start_dir() -> PathBuf {
    let cwd = std::env::current_dir().ok();
    let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let same =
        |a: &Path, b: &Path| a.canonicalize().unwrap_or(a.to_path_buf()) == b.canonicalize().unwrap_or(b.to_path_buf());
    match cwd {
        Some(c) if !exe.as_deref().is_some_and(|e| same(e, &c)) => c,
        cwd => dirs::home_dir().or(cwd).unwrap_or_else(|| PathBuf::from("/")),
    }
}

/// Whether a window whose frame starts at `p` would have its title bar on a
/// screen: one may have been unplugged since.
fn on_screen(target: &EventLoopWindowTarget<UserEvent>, p: PhysicalPosition<i32>) -> bool {
    // A point a little in from the corner, inside the title bar.
    let (x, y) = (p.x + 40, p.y + 15);
    target.available_monitors().any(|m| {
        let (at, size) = (m.position(), m.size());
        (at.x..at.x + size.width as i32).contains(&x) && (at.y..at.y + size.height as i32).contains(&y)
    })
}

fn page(dark: bool, state: serde_json::Value) -> String {
    // Safe inside <script>: no "</" to end it early.
    let state = state.to_string().replace("</", "<\\/");
    HTML.replace("{{THEME}}", if dark { "dark" } else { "light" })
        .replace("{{CSS}}", CSS)
        .replace("{{JS}}", &format!("{}\n{}", crate::serve::page_wheel(), JS.replace("/*{{STATE}}*/null", &state)))
}

impl App {
    /// The repository Find in Repo would search: the document's, or with
    /// no document the current folder's.
    pub(crate) fn find_repo_root(&self) -> Option<PathBuf> {
        match &self.doc {
            Some(doc) => doc.parent().and_then(search::repo_root),
            None => std::env::current_dir().ok().and_then(|d| search::repo_root(&d)),
        }
    }

    /// Greys out Find in Repo when there is no repository to search.
    pub(crate) fn update_find_repo(&self) {
        self.menu.find_repo.set_enabled(self.find_repo_root().is_some());
    }

    pub(crate) fn finder_id(&self) -> Option<WindowId> {
        self.finder.as_ref().map(|f| f.window.id())
    }

    /// The folder Find in Directories starts from: the document's, or with
    /// none open the one doqup started in.
    fn find_dirs_root(&self) -> PathBuf {
        match self.doc.as_ref().and_then(|d| d.parent()) {
            Some(dir) => dir.to_path_buf(),
            None => self.start_dir.clone(),
        }
    }

    /// The last search in `mode`, kept while doqup runs.
    fn finder_query(&self, mode: Mode) -> &str {
        match mode {
            Mode::Repo => &self.repo_query,
            Mode::Dirs => &self.dirs_query,
        }
    }

    /// Shows the Find in Repo or Find in Directories window, opening it if
    /// need be, for where the document now on show is.
    pub(crate) fn open_finder(&mut self, target: &EventLoopWindowTarget<UserEvent>, mode: Mode) {
        let root = match mode {
            Mode::Repo => match self.find_repo_root() {
                Some(root) => root,
                None => return self.toast("This document is not in a git repository", false),
            },
            Mode::Dirs => self.find_dirs_root(),
        };
        let query = self.finder_query(mode).to_string();
        if let Some(f) = &mut self.finder {
            f.window.set_minimized(false);
            f.window.set_focus();
            if f.root != root || f.mode != mode {
                // The other mode brings its own last search.
                let query = (f.mode != mode).then_some(query);
                f.mode = mode;
                self.set_finder_root(root, query.as_deref());
            } else {
                self.finder_js("finder.focusQuery()");
            }
            return;
        }
        let dark = self.dark.load(Ordering::Relaxed);
        self.settings.finder_window = saved_size(&self.settings);
        let saved = self.settings.finder_window.and_then(WindowState::sane);
        let size = saved.map(|w| LogicalSize::new(w.width, w.height)).unwrap_or(LogicalSize::new(760.0, 560.0));
        // Not tied to the main window, which comes in front of it when a
        // match is opened; the list stays for the next one.
        let builder = WindowBuilder::new()
            .with_title(title(mode, &root))
            .with_inner_size(size)
            .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
            .with_maximized(saved.is_some_and(|w| w.maximized))
            .with_window_icon(crate::icon::window_icon())
            .with_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
        // Where it was last, unless no screen shows that now; else where
        // the system puts it.
        let pos = saved.and_then(|w| Some(PhysicalPosition::new(w.x?, w.y?))).filter(|p| on_screen(target, *p));
        let builder = match pos {
            Some(p) => builder.with_position(p),
            None => builder,
        };
        let window = match builder.build(target) {
            Ok(w) => w,
            Err(e) => return self.toast(&format!("Cannot open {}: {e}", mode.name()), true),
        };
        window.set_background_color(Some(background(dark)));
        let proxy = self.proxy.clone();
        let builder = WebViewBuilder::new()
            .with_html(page(dark, state(mode, &root, Some(self.finder_query(mode)))))
            .with_ipc_handler(move |req| {
                let _ = proxy.send_event(UserEvent::FinderIpc(req.into_body()));
            })
            .with_navigation_handler(|url| url.starts_with("about:") || url.starts_with("data:"))
            .with_drag_drop_handler(|_| true)
            .with_background_color(background(dark))
            .with_devtools(cfg!(debug_assertions));
        #[cfg(target_os = "linux")]
        let webview = {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            builder.build_gtk(window.default_vbox().expect("tao window has no vbox"))
        };
        #[cfg(not(target_os = "linux"))]
        let webview = builder.build(&window);
        match webview {
            Ok(webview) => self.finder = Some(Finder { webview, window, mode, root, size, pos }),
            Err(e) => self.toast(&format!("Cannot open {}: {e}", mode.name()), true),
        }
    }

    pub(crate) fn close_finder(&mut self) {
        self.save_settings();
        self.finder = None;
    }

    pub(crate) fn finder_resized(&mut self) {
        if let Some(f) = &mut self.finder
            && !f.window.is_maximized()
            && !f.window.is_minimized()
        {
            f.size = f.window.inner_size().to_logical(f.window.scale_factor());
            if let Ok(p) = f.window.outer_position() {
                f.pos = Some(p);
            }
        }
    }

    /// The window's size now, if it is open; else as last saved, here or in
    /// another doqup.
    pub(crate) fn finder_settings(&self) -> Option<WindowState> {
        match &self.finder {
            Some(f) => WindowState {
                width: f.size.width,
                height: f.size.height,
                maximized: f.window.is_maximized(),
                x: f.pos.map(|p| p.x),
                y: f.pos.map(|p| p.y),
            }
            .sane(),
            None => saved_size(&self.settings),
        }
    }

    fn finder_js(&self, script: &str) {
        if let Some(f) = &self.finder
            && let Err(e) = f.webview.evaluate_script(script)
        {
            eprintln!("doqup: find window script error: {e}");
        }
    }

    pub(crate) fn finder_theme(&self, dark: bool) {
        if let Some(f) = &self.finder {
            f.window.set_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
            f.window.set_background_color(Some(background(dark)));
            let _ = f.webview.set_background_color(background(dark));
            self.finder_js(&format!("finder.setTheme({dark})"));
        }
    }

    pub(crate) fn finder_ipc(&mut self, msg: &str) {
        let msg: Msg = match serde_json::from_str(msg) {
            Ok(m) => m,
            Err(e) => return eprintln!("doqup: bad message from the find window: {e}: {msg}"),
        };
        match msg {
            Msg::Search { query } => self.repo_search(query),
            Msg::Open { path, query, occurrence } => self.open_match(&path, &query, occurrence),
            Msg::SetRoot { path } => match typed_dir(&path) {
                Ok(dir) => self.choose_finder_root(dir),
                Err(e) => self.finder_refused(&e),
            },
            Msg::Browse { path } => {
                let Some(f) = &self.finder else { return };
                let start = typed_dir(&path).unwrap_or_else(|_| f.root.clone());
                let what = "Choose a folder to search";
                if let Some(dir) = crate::dialogs::pick_folder(&f.window, what, Some(&start)) {
                    self.choose_finder_root(dir);
                }
            }
        }
    }

    /// Searches from `dir` from now on, just as chosen.
    fn choose_finder_root(&mut self, dir: PathBuf) {
        self.set_finder_root(dir, None);
    }

    /// Says why a folder cannot be searched, and shows the one that is again.
    fn finder_refused(&self, why: &str) {
        let Some(f) = &self.finder else { return };
        self.finder_js(&format!("finder.setRoot({}, false)", state(f.mode, &f.root, None)));
        self.finder_js(&format!("finder.message({}, true)", json!(why)));
    }

    /// Searches from `root` in the window's mode, and again for what is
    /// asked (or with `query`, for that).
    fn set_finder_root(&mut self, root: PathBuf, query: Option<&str>) {
        let Some(f) = &mut self.finder else { return };
        f.root = root;
        f.window.set_title(&title(f.mode, &f.root));
        let state = state(f.mode, &f.root, query);
        self.finder_js(&format!("finder.setRoot({state}, true)"));
    }

    /// Searches the repository in the background; the results come back as
    /// `UserEvent::FinderResults`, and only the latest search's are shown.
    fn repo_search(&mut self, query: String) {
        let Some(f) = &self.finder else { return };
        let mode = f.mode;
        match mode {
            Mode::Repo => self.repo_query = query.clone(),
            Mode::Dirs => self.dirs_query = query.clone(),
        }
        self.finder_search += 1;
        let (id, root, proxy) = (self.finder_search, f.root.clone(), self.proxy.clone());
        let Some(q) = Query::new(&query) else {
            return self.finder_js(&format!("finder.results({})", json!({ "id": id, "empty": true })));
        };
        std::thread::spawn(move || {
            let files = match mode {
                // git lists what is below `root` and not ignored; in no
                // repository, the folders are walked as Find in Directories does.
                Mode::Repo if search::repo_root(&root).is_some() => {
                    search::markdown_files(&root, search::is_markdown_source)
                }
                Mode::Repo => search::markdown_files_below(&root, search::is_markdown_source),
                Mode::Dirs => search::markdown_files_below(&root, search::is_markdown_source),
            };
            let results = search::search(&root, &files, &q);
            let _ = proxy.send_event(UserEvent::FinderResults(id, json!({ "id": id, "results": results })));
        });
    }

    pub(crate) fn finder_results(&self, id: u64, results: serde_json::Value) {
        if id == self.finder_search {
            self.finder_js(&format!("finder.results({results})"));
        }
    }

    /// Opens `path` in the main window, centred on match `occurrence` of
    /// `query`, the page finding it again in what it shows.
    fn open_match(&mut self, path: &Path, query: &str, occurrence: usize) {
        let inside = self.finder.as_ref().is_some_and(|f| path.starts_with(&f.root));
        let text = std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned());
        let (Some(q), true, Ok(text)) = (Query::new(query), inside, text) else {
            return self
                .finder_js(&format!("finder.message({}, true)", json!(format!("Cannot open {}", path.display()))));
        };
        let found = q.find_all(&text);
        let Some(&(start, _)) = found.get(occurrence) else {
            return self.finder_js("finder.message('That match is no longer in the file: search again', true)");
        };
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        self.find_text = query.to_string();
        let find = Some(json!({
            "query": query,
            "occurrence": occurrence,
            "total": found.len(),
            "line": &text[line_start..line_end],
            "lineNo": text[..start].matches('\n').count() + 1,
            "lines": text.matches('\n').count() + 1,
        }));
        // Within the document on show it is only a move.
        if self.doc.as_deref() == Some(path) {
            self.pending_find = find;
            self.visit(path.to_path_buf(), None);
        } else {
            self.leave(Leave::Open { path: path.to_path_buf(), find });
        }
        self.window.set_focus();
    }
}
