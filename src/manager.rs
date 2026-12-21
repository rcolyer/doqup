//! The Bookmark Manager: a window of its own for arranging bookmarks into
//! folders, adding, deleting and tracking them, and setting where each one
//! opens. Its page (`assets/manager.*`) sends each change here; this edits
//! `bookmarks.json` and sends the whole list back.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::Deserialize;
use serde_json::{Value, json};
use tao::dpi::LogicalSize;
use tao::event_loop::EventLoopWindowTarget;
use tao::window::{Theme, Window, WindowBuilder, WindowId};
use wry::{WebView, WebViewBuilder};

use crate::bookmarks::{self, Bookmark, Bookmarks, Item, Place, Step};
use crate::history::Position;
use crate::settings::{Settings, WindowState};
use crate::{App, Leave, UserEvent, background, render, step_label};

const HTML: &str = include_str!("../assets/manager.html");
const CSS: &str = include_str!("../assets/manager.css");
const JS: &str = include_str!("../assets/manager.js");

pub struct Manager {
    // Dropped before the window that holds it.
    webview: WebView,
    window: Window,
    /// Its size when last neither maximized nor minimized, in logical pixels.
    size: LogicalSize<f64>,
}

/// Smaller than this the manager's two panes do not fit.
const MIN_WIDTH: f64 = 560.0;
const MIN_HEIGHT: f64 = 360.0;

/// The share of the width the list takes, unless the user moves the divider.
const SPLIT: f64 = 0.55;

/// A share of the width the list may take: the page keeps both panes wide
/// enough besides.
fn split(ratio: f64) -> Option<f64> {
    (ratio.is_finite() && (0.1..=0.9).contains(&ratio)).then_some(ratio)
}

/// The manager's window and divider in the settings file now, else
/// `fallback`'s.
fn saved_manager(fallback: &Settings) -> (Option<WindowState>, Option<f64>) {
    let file = Settings::path().map(|p| Settings::load_from(&p));
    let file = file.as_ref().unwrap_or(fallback);
    (file.manager_window.or(fallback.manager_window), file.manager_split.or(fallback.manager_split))
}

impl Manager {
    pub fn id(&self) -> WindowId {
        self.window.id()
    }
}

/// Messages from the manager's page.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Msg {
    Ready,
    Move {
        id: u64,
        target: Option<u64>,
        place: Place,
    },
    /// A bookmark, or a folder (whose entries move out of it).
    Delete {
        id: u64,
    },
    DeleteMissing,
    Track {
        id: u64,
        on: bool,
    },
    Add {
        path: String,
        track: bool,
        folder: Option<u64>,
    },
    /// Choose a file for Add, starting from `path`'s folder.
    Browse {
        path: String,
    },
    NewFolder {
        parent: Option<u64>,
    },
    Rename {
        id: u64,
        name: String,
    },
    /// Open the bookmark `after` blocks below heading `heading` (or the top).
    Position {
        id: u64,
        heading: Option<String>,
        after: usize,
    },
    Outline {
        id: u64,
    },
    Open {
        id: u64,
    },
    /// The divider moved: the list takes `ratio` of the width.
    Split {
        ratio: f64,
    },
}

fn page(dark: bool, split: f64) -> String {
    HTML.replace("{{THEME}}", if dark { "dark" } else { "light" })
        .replace("{{SPLIT}}", &format!("{:.4}", split))
        .replace("{{CSS}}", CSS)
        .replace("{{JS}}", &format!("{}\n{JS}", crate::serve::page_wheel()))
}

/// A path typed in by hand: `~/` is the home folder; anything else must
/// be a full path.
fn typed_path(text: &str) -> Result<PathBuf, String> {
    let text = text.trim().trim_matches(|c| c == '"' || c == '\'');
    if text.is_empty() {
        return Err("Type the path of a file, or choose one with Browse".into());
    }
    let path = match text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")).or((text == "~").then_some("")) {
        Some(rest) => dirs::home_dir().ok_or("There is no home folder to start ~ from")?.join(rest),
        None => PathBuf::from(text),
    };
    if !path.is_absolute() {
        return Err(format!("“{text}” is not a full path: start it from the top of the disk, or with ~/"));
    }
    if !path.is_file() {
        return Err(format!("There is no file at {}", path.display()));
    }
    Ok(path)
}

impl App {
    pub(crate) fn manager_id(&self) -> Option<WindowId> {
        self.manager.as_ref().map(Manager::id)
    }

    /// Shows the Bookmark Manager, opening it if need be.
    pub(crate) fn open_manager(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        if let Some(m) = &self.manager {
            m.window.set_minimized(false);
            m.window.set_focus();
            return;
        }
        let dark = self.dark.load(Ordering::Relaxed);
        // As last left, here or in another doqup.
        (self.settings.manager_window, self.settings.manager_split) = saved_manager(&self.settings);
        let saved = self.settings.manager_window.and_then(WindowState::sane);
        let ratio = self.settings.manager_split.and_then(split).unwrap_or(SPLIT);
        let size = saved.map(|w| LogicalSize::new(w.width, w.height)).unwrap_or(LogicalSize::new(820.0, 560.0));
        let builder = WindowBuilder::new()
            .with_title("Bookmark Manager — doqup")
            .with_inner_size(size)
            .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
            .with_maximized(saved.is_some_and(|w| w.maximized))
            .with_window_icon(crate::icon::window_icon())
            .with_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
        #[cfg(target_os = "linux")]
        let builder = {
            use tao::platform::unix::{WindowBuilderExtUnix, WindowExtUnix};
            builder.with_transient_for(self.window.gtk_window())
        };
        #[cfg(target_os = "windows")]
        let builder = {
            use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
            builder.with_owner_window(self.window.hwnd() as _)
        };
        let window = match builder.build(target) {
            Ok(w) => w,
            Err(e) => return self.toast(&format!("Cannot open the Bookmark Manager: {e}"), true),
        };
        window.set_background_color(Some(background(dark)));
        let proxy = self.proxy.clone();
        let builder = WebViewBuilder::new()
            .with_html(page(dark, ratio))
            .with_ipc_handler(move |req| {
                let _ = proxy.send_event(UserEvent::ManagerIpc(req.into_body()));
            })
            // Links and drops have no place here.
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
            Ok(webview) => self.manager = Some(Manager { webview, window, size }),
            Err(e) => self.toast(&format!("Cannot open the Bookmark Manager: {e}"), true),
        }
    }

    pub(crate) fn close_manager(&mut self) {
        self.save_settings();
        self.manager = None;
    }

    /// Notes the manager's size, unless maximized or minimized.
    pub(crate) fn manager_resized(&mut self) {
        if let Some(m) = &mut self.manager
            && !m.window.is_maximized()
            && !m.window.is_minimized()
        {
            m.size = m.window.inner_size().to_logical(m.window.scale_factor());
        }
    }

    /// The manager's window and divider as they are now, if it is open;
    /// else as last saved, here or in another doqup.
    pub(crate) fn manager_settings(&self) -> (Option<WindowState>, Option<f64>) {
        match &self.manager {
            Some(m) => (
                WindowState {
                    width: m.size.width,
                    height: m.size.height,
                    maximized: m.window.is_maximized(),
                    x: None,
                    y: None,
                }
                .sane(),
                self.settings.manager_split,
            ),
            None => saved_manager(&self.settings),
        }
    }

    fn manager_js(&self, script: &str) {
        if let Some(m) = &self.manager
            && let Err(e) = m.webview.evaluate_script(script)
        {
            eprintln!("doqup: manager script error: {e}");
        }
    }

    fn manager_message(&self, text: &str, error: bool) {
        self.manager_js(&format!("manager.message({}, {error})", json!(text)));
    }

    pub(crate) fn manager_theme(&self, dark: bool) {
        if let Some(m) = &self.manager {
            m.window.set_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
            m.window.set_background_color(Some(background(dark)));
            let _ = m.webview.set_background_color(background(dark));
            self.manager_js(&format!("manager.setTheme({dark})"));
        }
    }

    /// Sends the bookmarks to the manager, if it is open. `select`: the
    /// entry to select; `rename`: and put its name up for editing.
    pub(crate) fn manager_state(&self, select: Option<u64>, rename: bool) {
        if self.manager.is_none() {
            return;
        }
        let state = match Bookmarks::path().map(|p| Bookmarks::load_from(&p)) {
            None => json!({ "items": [], "folders": [], "missing": 0, "error": "There is no folder for settings." }),
            Some(Err(e)) => json!({
                "items": [], "folders": [], "missing": 0,
                "error": format!("{e}. Fix or remove the file to manage bookmarks."),
            }),
            Some(Ok(list)) => {
                let homes = bookmarks::homes();
                let folders: Vec<Value> =
                    list.folders().into_iter().map(|(id, path)| json!({ "id": id, "path": path })).collect();
                json!({
                    "items": self.manager_items(&list.bookmarks, &homes),
                    "folders": folders,
                    "missing": list.missing().len(),
                    "error": null,
                })
            }
        };
        let mut state = state;
        state["select"] = json!(select);
        state["rename"] = json!(rename);
        self.manager_js(&format!("manager.setState({state})"));
    }

    fn manager_items(&self, items: &[Item], homes: &[(Option<String>, PathBuf)]) -> Vec<Value> {
        items
            .iter()
            .map(|item| match item {
                Item::Folder(f) => json!({
                    "kind": "folder", "id": f.id, "name": f.folder,
                    "items": self.manager_items(&f.items, homes),
                }),
                Item::Bookmark(b) => {
                    let label = bookmarks::label(&b.current.file, homes);
                    let pos = &b.current.scroll;
                    json!({
                        "kind": "bookmark", "id": b.id,
                        "label": format!("{}{}", label.fixed, label.path),
                        "path": b.current.file.display().to_string(),
                        "track": b.track,
                        "missing": !b.current.file.is_file(),
                        "inUse": self.tracking == Some(b.id),
                        "pos": {
                            "heading": pos.heading, "after": pos.after, "block": pos.block,
                            "offset": pos.offset, "exact": pos.width.is_some(),
                        },
                    })
                }
            })
            .collect()
    }

    /// Changes the bookmarks file with `change`, which returns what to tell
    /// the person (or why it could not), and what to select. Then lists the
    /// result in the menus and the manager. True if it was done.
    fn manager_edit(
        &mut self,
        change: impl FnOnce(&mut Self, &mut Bookmarks) -> Result<(String, Option<u64>), String>,
    ) -> bool {
        let Some(path) = Bookmarks::path() else { return false };
        let mut list = match Bookmarks::load_from(&path) {
            Ok(list) => list,
            Err(e) => {
                self.manager_message(&e, true);
                return false;
            }
        };
        match change(self, &mut list) {
            Ok((done, select)) => {
                if let Err(e) = list.save_to(&path) {
                    self.manager_message(&format!("Cannot save bookmarks to {}: {e}", path.display()), true);
                    return false;
                }
                self.show_bookmarks();
                self.manager_state(select, false);
                if !done.is_empty() {
                    self.manager_message(&done, false);
                }
                true
            }
            Err(e) => {
                self.manager_message(&e, true);
                false
            }
        }
    }

    pub(crate) fn manager_ipc(&mut self, msg: &str) {
        let msg: Msg = match serde_json::from_str(msg) {
            Ok(m) => m,
            Err(e) => return eprintln!("doqup: bad message from the manager: {e}: {msg}"),
        };
        match msg {
            Msg::Ready => self.manager_state(None, false),
            Msg::Split { ratio } => {
                if let Some(ratio) = split(ratio) {
                    self.settings.manager_split = Some(ratio);
                    self.save_settings();
                }
            }
            Msg::Move { id, target, place } => {
                self.manager_edit(|_, list| {
                    if list.move_item(id, target, place) {
                        Ok((String::new(), Some(id)))
                    } else {
                        Err("It cannot go there".into())
                    }
                });
            }
            Msg::Delete { id } => {
                self.manager_edit(|app, list| {
                    if let Some(b) = list.delete(id) {
                        if app.tracking == Some(id) {
                            app.tracking = None;
                        }
                        Ok((format!("Deleted the bookmark of {}", b.current.file.display()), None))
                    } else if list.remove_folder(id) {
                        Ok(("Removed the folder".into(), None))
                    } else {
                        Err("That bookmark is gone".into())
                    }
                });
            }
            Msg::DeleteMissing => {
                self.manager_edit(|app, list| {
                    let gone = list.missing();
                    for id in &gone {
                        list.delete(*id);
                    }
                    if app.tracking.is_some_and(|t| gone.contains(&t)) {
                        app.tracking = None;
                    }
                    let s = if gone.len() == 1 { "" } else { "s" };
                    Ok((format!("Deleted {} bookmark{s} whose file is missing", gone.len()), None))
                });
            }
            Msg::Track { id, on } => {
                self.manager_edit(|app, list| {
                    let b = list.get_mut(id).ok_or("That bookmark is gone")?;
                    b.track = on;
                    if !on && app.tracking == Some(id) {
                        app.tracking = None;
                    }
                    let done = if on {
                        "Tracking: from when you next open it, it follows your reading"
                    } else {
                        "No longer tracked"
                    };
                    Ok((done.into(), Some(id)))
                });
            }
            Msg::Add { path, track, folder } => {
                let file = match typed_path(&path) {
                    Ok(f) => f,
                    Err(e) => return self.manager_message(&e, true),
                };
                let done = self.manager_edit(|app, list| {
                    let bookmark = Bookmark {
                        current: Step { label: step_label(&file, None), file: file.clone(), ..Default::default() },
                        gfm: app.flavor.gfm,
                        pandoc: app.flavor.pandoc,
                        extra: app.flavor.extra,
                        track,
                        ..Default::default()
                    };
                    let id = list.add_to(bookmark, folder);
                    Ok((format!("Added {}", file.display()), Some(id)))
                });
                if done {
                    self.manager_js("manager.added()");
                }
            }
            Msg::Browse { path } => {
                let start = PathBuf::from(path.trim());
                let dir = start
                    .parent()
                    .filter(|d| d.is_dir())
                    .map(Path::to_path_buf)
                    .or_else(|| self.doc.as_ref().and_then(|d| d.parent()).map(Path::to_path_buf));
                let Some(m) = &self.manager else { return };
                if let Some(file) = crate::dialogs::open_markdown(&m.window, dir.as_deref()) {
                    self.manager_js(&format!("manager.setAddPath({})", json!(file.display().to_string())));
                }
            }
            Msg::NewFolder { parent } => {
                let Some(path) = Bookmarks::path() else { return };
                let mut list = match Bookmarks::load_from(&path) {
                    Ok(list) => list,
                    Err(e) => return self.manager_message(&e, true),
                };
                let id = list.add_folder("New Folder", parent);
                if let Err(e) = list.save_to(&path) {
                    return self.manager_message(&format!("Cannot save bookmarks to {}: {e}", path.display()), true);
                }
                self.show_bookmarks();
                self.manager_state(Some(id), true);
            }
            Msg::Rename { id, name } => {
                self.manager_edit(|_, list| {
                    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                    if name.is_empty() {
                        return Err("A folder needs a name".into());
                    }
                    list.folder_mut(id).ok_or("That folder is gone")?.folder = name;
                    Ok((String::new(), Some(id)))
                });
            }
            Msg::Position { id, heading, after } => {
                self.manager_edit(|_, list| {
                    let b = list.get_mut(id).ok_or("That bookmark is gone")?;
                    b.current.scroll = match heading {
                        Some(h) => Position { heading: Some(h), after, ..Default::default() },
                        None if after == 0 => Position::top(),
                        None => Position { block: Some(after), ..Default::default() },
                    };
                    Ok(("The bookmark opens there now".into(), Some(id)))
                });
            }
            Msg::Outline { id } => {
                let list = Bookmarks::path().and_then(|p| Bookmarks::load_from(&p).ok());
                let headings = list.as_ref().and_then(|l| l.get(id)).filter(|b| b.current.file.is_file()).map(|b| {
                    let html = render::render_file(&b.current.file, b.flavor());
                    render::outline(&html)
                });
                self.manager_js(&format!("manager.setOutline({id}, {})", json!(headings)));
            }
            Msg::Open { id } => self.leave(Leave::Bookmark { id, manager: true }),
        }
    }

    /// Done with the manager once the bookmark's document is on show; if it
    /// cannot be, the manager stays to say why.
    pub(crate) fn manager_opened(&mut self, opened: bool) {
        if opened {
            self.close_manager();
            self.window.set_focus();
        } else {
            self.manager_message("Cannot open that bookmark: the main window says why", true);
            self.manager_state(None, false);
        }
    }
}
