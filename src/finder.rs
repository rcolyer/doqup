//! Find in Repo: a window of its own that searches the Markdown files of
//! the git repository holding the document (or, with none open, the current
//! folder) and lists the matching lines. Choosing one opens its file in the
//! main window, at that match. The search itself is in `search.rs`; its
//! page is `assets/finder.*`.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::Deserialize;
use serde_json::json;
use tao::dpi::LogicalSize;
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

pub struct Finder {
    // Dropped before the window that holds it.
    webview: WebView,
    window: Window,
    /// The repository searched.
    root: PathBuf,
    /// Its size when last neither maximized nor minimized, in logical pixels.
    size: LogicalSize<f64>,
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
}

/// The window's size in the settings file now, else `fallback`'s.
fn saved_size(fallback: &Settings) -> Option<WindowState> {
    Settings::path().map(|p| Settings::load_from(&p)).and_then(|s| s.finder_window).or(fallback.finder_window)
}

/// A name for the repository at `root`: its folder's.
fn repo_name(root: &Path) -> String {
    root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.display().to_string())
}

fn page(dark: bool, root: &Path, query: &str) -> String {
    let state = json!({ "root": root.display().to_string(), "name": repo_name(root), "query": query });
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

    /// Shows the Find in Repo window, opening it if need be, for the
    /// repository of the document now on show.
    pub(crate) fn open_finder(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        let Some(root) = self.find_repo_root() else {
            return self.toast("This document is not in a git repository", false);
        };
        if let Some(f) = &mut self.finder {
            f.window.set_minimized(false);
            f.window.set_focus();
            if f.root != root {
                f.root = root.clone();
                f.window.set_title(&format!("Find in {} — doqup", repo_name(&root)));
                let state = json!({ "root": root.display().to_string(), "name": repo_name(&root) });
                self.finder_js(&format!("finder.setRoot({state})"));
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
            .with_title(format!("Find in {} — doqup", repo_name(&root)))
            .with_inner_size(size)
            .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
            .with_maximized(saved.is_some_and(|w| w.maximized))
            .with_window_icon(crate::icon::window_icon())
            .with_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
        let window = match builder.build(target) {
            Ok(w) => w,
            Err(e) => return self.toast(&format!("Cannot open Find in Repo: {e}"), true),
        };
        window.set_background_color(Some(background(dark)));
        let proxy = self.proxy.clone();
        let builder = WebViewBuilder::new()
            .with_html(page(dark, &root, &self.repo_query))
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
            Ok(webview) => self.finder = Some(Finder { webview, window, root, size }),
            Err(e) => self.toast(&format!("Cannot open Find in Repo: {e}"), true),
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
        }
    }

    /// The window's size now, if it is open; else as last saved, here or in
    /// another doqup.
    pub(crate) fn finder_settings(&self) -> Option<WindowState> {
        match &self.finder {
            Some(f) => {
                WindowState { width: f.size.width, height: f.size.height, maximized: f.window.is_maximized() }.sane()
            }
            None => saved_size(&self.settings),
        }
    }

    fn finder_js(&self, script: &str) {
        if let Some(f) = &self.finder
            && let Err(e) = f.webview.evaluate_script(script)
        {
            eprintln!("doqup: find in repo script error: {e}");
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
            Err(e) => return eprintln!("doqup: bad message from Find in Repo: {e}: {msg}"),
        };
        match msg {
            Msg::Search { query } => self.repo_search(query),
            Msg::Open { path, query, occurrence } => self.open_match(&path, &query, occurrence),
        }
    }

    /// Searches the repository in the background; the results come back as
    /// `UserEvent::FinderResults`, and only the latest search's are shown.
    fn repo_search(&mut self, query: String) {
        let Some(f) = &self.finder else { return };
        self.repo_query = query.clone();
        self.finder_search += 1;
        let (id, root, proxy) = (self.finder_search, f.root.clone(), self.proxy.clone());
        let Some(q) = Query::new(&query) else {
            return self.finder_js(&format!("finder.results({})", json!({ "id": id, "empty": true })));
        };
        std::thread::spawn(move || {
            let files = search::markdown_files(&root, search::is_markdown_source);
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
