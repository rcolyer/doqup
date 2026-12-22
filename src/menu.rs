//! The native menu bar.

#[cfg(not(target_os = "linux"))]
use muda::AboutMetadata;
use muda::accelerator::Accelerator;
use muda::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tao::window::Window;

use crate::render::Flavor;

pub mod clicks;

pub const OPEN: &str = "open";
pub const RELOAD: &str = "reload";
pub const EDIT: &str = "edit";
pub const PREFERENCES: &str = "preferences";
pub const FIND: &str = "find";
pub const FIND_REPO: &str = "find_repo";
pub const FIND_DIRS: &str = "find_dirs";
#[cfg(target_os = "linux")]
pub const ABOUT: &str = "about";
pub const GUIDE: &str = "guide";
pub const PRINT: &str = "print";
pub const EXPORT_PDF: &str = "export_pdf";
pub const QUIT: &str = "quit";
pub const GFM: &str = "gfm";
pub const PANDOC: &str = "pandoc";
pub const EXTRA: &str = "extra";
pub const DARK: &str = "dark";
pub const ZOOM_IN: &str = "zoom_in";
pub const ZOOM_OUT: &str = "zoom_out";
pub const ZOOM_RESET: &str = "zoom_reset";
pub const BOOKMARK_ADD: &str = "bookmark_add";
pub const BOOKMARK_ADD_TRACK: &str = "bookmark_add_track";
/// Followed by a folder's id: Add, or Add and Track, into that folder.
pub const BOOKMARK_ADD_IN: &str = "bookmark_add_in:";
pub const BOOKMARK_ADD_TRACK_IN: &str = "bookmark_add_track_in:";
pub const BOOKMARK_MANAGER: &str = "bookmark_manager";
/// Followed by a bookmark's id.
pub const BOOKMARK_OPEN: &str = "bookmark_open:";
pub const BOOKMARK_UPDATE: &str = "bookmark_update:";
pub const BOOKMARK_UPDATE_TRACK: &str = "bookmark_update_track:";
pub const BOOKMARK_DELETE: &str = "bookmark_delete:";

pub struct AppMenu {
    menu: Menu,
    /// Greyed out unless there is a repository to search.
    pub find_repo: MenuItem,
    pub gfm: CheckMenuItem,
    pub pandoc: CheckMenuItem,
    pub extra: CheckMenuItem,
    pub dark: CheckMenuItem,
    bookmarks: Submenu,
    update: Submenu,
    update_track: Submenu,
    delete: Submenu,
    /// Made macOS's Help menu once the menu bar is in place.
    #[cfg(target_os = "macos")]
    help: Submenu,
}

/// The fixed items at the top of the Bookmarks menu: Add, Add and Track,
/// Update, Update and Track, Delete, Bookmark Manager and a separator. The bookmarks follow.
const BOOKMARKS_FIXED: usize = 7;

/// An entry of the bookmark menus.
pub enum Entry {
    Bookmark { id: u64, label: String },
    Folder { id: u64, name: String, items: Vec<Entry> },
}

impl Entry {
    fn folders(entries: &[Entry]) -> impl Iterator<Item = (u64, &str, &[Entry])> {
        entries.iter().filter_map(|e| match e {
            Entry::Folder { id, name, items } => Some((*id, name.as_str(), items.as_slice())),
            Entry::Bookmark { .. } => None,
        })
    }
}

/// A submenu that, clicked itself rather than one of its items, runs `cmd`;
/// `subs` are its own such submenus, by their place in it. muda runs no
/// command for a submenu, so `clicks` does this by platform.
#[derive(Debug, Clone, PartialEq)]
pub struct Click {
    pub pos: usize,
    pub cmd: String,
    pub subs: Vec<Click>,
}

/// The submenu of Add (`cmd` BOOKMARK_ADD) or Add and Track, given the
/// folders: Top Level, which adds as a plain Add does, then each folder.
/// Returns how its submenus are clicked.
fn add_menu(menu: &Submenu, entries: &[Entry], top: &str, cmd_in: &str, accel: Option<Accelerator>) -> Vec<Click> {
    let _ = menu.append(&MenuItem::with_id(top, "&Top Level", true, accel));
    let _ = menu.append(&PredefinedMenuItem::separator());
    add_folders(menu, entries, cmd_in);
    add_clicks(entries, cmd_in, 2)
}

/// Appends a folder with no folders in it as an item, any other as a
/// submenu that starts with an item for the folder itself.
fn add_folders(menu: &Submenu, entries: &[Entry], cmd_in: &str) {
    for (id, name, items) in Entry::folders(entries) {
        let cmd = format!("{cmd_in}{id}");
        let name = name.replace('&', "&&");
        if Entry::folders(items).next().is_none() {
            let _ = menu.append(&MenuItem::with_id(cmd, name, true, None));
            continue;
        }
        let sub = Submenu::new(&name, true);
        let _ = sub.append(&MenuItem::with_id(&cmd, &name, true, None));
        let _ = sub.append(&PredefinedMenuItem::separator());
        add_folders(&sub, items, cmd_in);
        let _ = menu.append(&sub);
    }
}

/// The submenus `add_folders` makes of `entries`, which start at place
/// `first` of their menu, as `Click`s. Kept apart from the menus so it can
/// be tested where menus can only be made on the main thread (macOS).
fn add_clicks(entries: &[Entry], cmd_in: &str, first: usize) -> Vec<Click> {
    Entry::folders(entries)
        .enumerate()
        .filter(|(_, (_, _, items))| Entry::folders(items).next().is_some())
        .map(|(pos, (id, _, items))| Click {
            pos: first + pos,
            cmd: format!("{cmd_in}{id}"),
            // In a folder's submenu, the folder itself and a separator come first.
            subs: add_clicks(items, cmd_in, 2),
        })
        .collect()
}

/// Appends `entries` to `menu`, each bookmark as the command `cmd` and its
/// id, each folder as a submenu.
fn fill(menu: &Submenu, entries: &[Entry], cmd: &str) {
    for entry in entries {
        // Labels are names, not mnemonics.
        match entry {
            Entry::Bookmark { id, label } => {
                let _ = menu.append(&MenuItem::with_id(format!("{cmd}{id}"), label.replace('&', "&&"), true, None));
            }
            Entry::Folder { name, items, .. } => {
                let sub = Submenu::new(name.replace('&', "&&"), true);
                if items.is_empty() {
                    let _ = sub.append(&MenuItem::new("(empty)", false, None));
                }
                fill(&sub, items, cmd);
                let _ = menu.append(&sub);
            }
        }
    }
}

/// Marks a tracked bookmark in the menus.
pub const TRACKED_MARK: &str = "* ";

fn accel(s: &str) -> Option<Accelerator> {
    s.parse().ok()
}

/// The license, whose first line is the copyright notice.
pub const LICENSE: &str = include_str!("../LICENSE.txt");

pub fn copyright() -> &'static str {
    LICENSE.lines().next().unwrap_or_default().trim()
}

/// The About item. On Linux doqup shows its own About window (see
/// `about::show`), as muda's cannot be resized, which leaves the license
/// text in a small box.
#[cfg(target_os = "linux")]
fn about() -> MenuItem {
    MenuItem::with_id(ABOUT, "&About doqup", true, None)
}

#[cfg(not(target_os = "linux"))]
fn about() -> PredefinedMenuItem {
    // These About windows have room for a license notice only; macOS's
    // shows no license at all, so there it goes with the copyright.
    let notice = "GNU General Public License, version 3 (GPL-3.0). doqup comes with ABSOLUTELY NO WARRANTY; \
                  you may redistribute it under the terms of the GPL-3.0.";
    let copyright = if cfg!(target_os = "macos") {
        format!("{}\nLicensed under the GNU GPL, version 3.", copyright())
    } else {
        copyright().to_string()
    };
    let meta = AboutMetadata {
        name: Some("doqup".into()),
        version: Some(env!("CARGO_PKG_VERSION").into()),
        comments: Some(env!("CARGO_PKG_DESCRIPTION").into()),
        copyright: Some(copyright),
        license: Some(notice.into()),
        icon: crate::icon::about_logo(),
        ..Default::default()
    };
    PredefinedMenuItem::about(Some("About doqup"), Some(meta))
}

impl AppMenu {
    pub fn new(flavor: Flavor, dark: bool) -> AppMenu {
        let menu = Menu::new();
        let gfm =
            CheckMenuItem::with_id(GFM, "&GitHub Flavored Markdown", true, flavor.gfm, accel("CmdOrCtrl+Shift+G"));
        let pandoc =
            CheckMenuItem::with_id(PANDOC, "&Pandoc Extensions", true, flavor.pandoc, accel("CmdOrCtrl+Shift+D"));
        let extra = CheckMenuItem::with_id(EXTRA, "E&xtra Languages", true, flavor.extra, accel("CmdOrCtrl+Shift+X"));
        let dark_item = CheckMenuItem::with_id(DARK, "&Dark Mode", true, dark, None);

        let open = MenuItem::with_id(OPEN, "&Open…", true, accel("CmdOrCtrl+O"));
        let reload = MenuItem::with_id(RELOAD, "&Reload", true, accel("CmdOrCtrl+R"));
        let edit_md = MenuItem::with_id(EDIT, "&Edit md", true, accel("CmdOrCtrl+E"));
        let print = MenuItem::with_id(PRINT, "&Print…", true, accel("CmdOrCtrl+P"));
        let export = MenuItem::with_id(EXPORT_PDF, "&Export PDF…", true, accel("CmdOrCtrl+Shift+E"));
        let sep = PredefinedMenuItem::separator;

        #[cfg(target_os = "macos")]
        {
            let app = Submenu::with_items(
                "doqup",
                true,
                &[
                    &about(),
                    &sep(),
                    &PredefinedMenuItem::services(None),
                    &sep(),
                    &PredefinedMenuItem::hide(None),
                    &PredefinedMenuItem::hide_others(None),
                    &PredefinedMenuItem::show_all(None),
                    &sep(),
                    &PredefinedMenuItem::quit(None),
                ],
            )
            .unwrap();
            menu.append(&app).unwrap();
        }

        let file = Submenu::with_items("&File", true, &[&open, &reload, &edit_md, &sep(), &print, &export]).unwrap();
        #[cfg(not(target_os = "macos"))]
        file.append_items(&[&sep(), &MenuItem::with_id(QUIT, "&Quit", true, accel("CmdOrCtrl+Q"))]).unwrap();

        let find_repo = MenuItem::with_id(FIND_REPO, "Find in &Repo…", false, accel("CmdOrCtrl+Shift+F"));
        let edit = Submenu::with_items(
            "&Edit",
            true,
            &[
                &PredefinedMenuItem::copy(None),
                &PredefinedMenuItem::select_all(None),
                &sep(),
                &MenuItem::with_id(FIND, "&Find…", true, accel("CmdOrCtrl+F")),
                &find_repo,
                &MenuItem::with_id(FIND_DIRS, "Find in &Directories…", true, None),
                &sep(),
                &MenuItem::with_id(PREFERENCES, "Pr&eferences…", true, accel("CmdOrCtrl+Comma")),
            ],
        )
        .unwrap();

        let view = Submenu::with_items(
            "&View",
            true,
            &[
                &gfm,
                &pandoc,
                &extra,
                &sep(),
                &dark_item,
                &sep(),
                &MenuItem::with_id(ZOOM_IN, "Zoom &In", true, accel("CmdOrCtrl+Equal")),
                &MenuItem::with_id(ZOOM_OUT, "Zoom &Out", true, accel("CmdOrCtrl+Minus")),
                &MenuItem::with_id(ZOOM_RESET, "&Actual Size", true, accel("CmdOrCtrl+Digit0")),
            ],
        )
        .unwrap();
        let update = Submenu::new("&Update", false);
        let update_track = Submenu::new("Update and &Track", false);
        let delete = Submenu::new("&Delete", false);
        let bookmarks = Submenu::with_items(
            "&Bookmarks",
            true,
            &[
                &MenuItem::with_id(BOOKMARK_ADD, "&Add", true, accel("CmdOrCtrl+D")),
                &MenuItem::with_id(BOOKMARK_ADD_TRACK, "Add a&nd Track", true, None),
                &update,
                &update_track,
                &delete,
                &MenuItem::with_id(BOOKMARK_MANAGER, "Bookmark &Manager…", true, None),
                &sep(),
            ],
        )
        .unwrap();
        menu.append_items(&[&file, &edit, &bookmarks, &view]).unwrap();

        let guide = MenuItem::with_id(GUIDE, "&Using doqup", true, None);
        // On macOS About is in the app menu.
        #[cfg(target_os = "macos")]
        let help = Submenu::with_items("Help", true, &[&guide]).unwrap();
        #[cfg(not(target_os = "macos"))]
        let help = Submenu::with_items("&Help", true, &[&guide, &sep(), &about()]).unwrap();
        menu.append(&help).unwrap();

        AppMenu {
            menu,
            find_repo,
            gfm,
            pandoc,
            extra,
            dark: dark_item,
            bookmarks,
            update,
            update_track,
            delete,
            #[cfg(target_os = "macos")]
            help,
        }
    }

    /// Lists `entries` in the Bookmarks menu and in its Update and Delete
    /// menus, folders as submenus. A tracked bookmark's label starts with
    /// `TRACKED_MARK`. With folders, Add and Add and Track become submenus
    /// of the folders to add into; clicked themselves they still add at the
    /// top level, where the platform allows (see `clicks`).
    pub fn set_bookmarks(&self, window: &Window, entries: &[Entry]) {
        while self.bookmarks.items().len() > BOOKMARKS_FIXED {
            self.bookmarks.remove_at(BOOKMARKS_FIXED);
        }
        self.bookmarks.remove_at(0);
        self.bookmarks.remove_at(0);
        let mut clicks = Vec::new();
        if Entry::folders(entries).next().is_none() {
            let _ = self.bookmarks.insert(&MenuItem::with_id(BOOKMARK_ADD, "&Add", true, accel("CmdOrCtrl+D")), 0);
            let _ = self.bookmarks.insert(&MenuItem::with_id(BOOKMARK_ADD_TRACK, "Add a&nd Track", true, None), 1);
        } else {
            let add = Submenu::new("&Add", true);
            let subs = add_menu(&add, entries, BOOKMARK_ADD, BOOKMARK_ADD_IN, accel("CmdOrCtrl+D"));
            clicks.push(Click { pos: 0, cmd: BOOKMARK_ADD.into(), subs });
            let add_track = Submenu::new("Add a&nd Track", true);
            let subs = add_menu(&add_track, entries, BOOKMARK_ADD_TRACK, BOOKMARK_ADD_TRACK_IN, None);
            clicks.push(Click { pos: 1, cmd: BOOKMARK_ADD_TRACK.into(), subs });
            let _ = self.bookmarks.insert(&add, 0);
            let _ = self.bookmarks.insert(&add_track, 1);
        }
        clicks::set(&self.menu, window, &clicks);
        for menu in [&self.update, &self.update_track, &self.delete] {
            while menu.remove_at(0).is_some() {}
            menu.set_enabled(!entries.is_empty());
        }
        if entries.is_empty() {
            let _ = self.bookmarks.append(&MenuItem::new("No bookmarks", false, None));
        }
        for (menu, cmd) in [
            (&self.bookmarks, BOOKMARK_OPEN),
            (&self.update, BOOKMARK_UPDATE),
            (&self.update_track, BOOKMARK_UPDATE_TRACK),
            (&self.delete, BOOKMARK_DELETE),
        ] {
            fill(menu, entries, cmd);
        }
    }

    pub fn attach(&self, window: &Window) {
        #[cfg(target_os = "linux")]
        {
            use tao::platform::unix::WindowExtUnix;
            let _ = self.menu.init_for_gtk_window(window.gtk_window(), window.default_vbox());
        }
        #[cfg(target_os = "windows")]
        {
            use tao::platform::windows::WindowExtWindows;
            let _ = unsafe { self.menu.init_for_hwnd(window.hwnd()) };
        }
        #[cfg(target_os = "macos")]
        {
            let _ = window;
            self.menu.init_for_nsapp();
            self.help.set_as_help_menu_for_nsapp();
        }
    }
}

/// How much wider than its label a menu is: its border, an item's padding,
/// and room for the arrow of a submenu. Menus also give every item room
/// for the widest shortcut in them, Add's.
const MENU_CHROME: f64 = 72.0;
const ADD_SHORTCUT: &str = if cfg!(target_os = "macos") { "⌘D" } else { "Ctrl+D" };

/// The widest a bookmark's label may be, in logical pixels, so that a menu
/// listing it is at most a third of the screen's width.
pub fn bookmark_label_width(window: &Window) -> f64 {
    let screen = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
        .map(|m| m.size().to_logical::<f64>(m.scale_factor()).width)
        .unwrap_or(1920.0);
    (screen / 3.0 - MENU_CHROME - text_width(window, ADD_SHORTCUT)).max(120.0)
}

/// The width of `text` in the menu font, in logical pixels.
#[cfg(target_os = "linux")]
pub fn text_width(window: &Window, text: &str) -> f64 {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;
    // GTK menus use the window's font.
    let layout = window.gtk_window().create_pango_layout(Some(text));
    layout.pixel_size().0 as f64
}

#[cfg(target_os = "windows")]
pub fn text_width(window: &Window, text: &str) -> f64 {
    use windows::Win32::Graphics::Gdi::{
        CreateFontIndirectW, DeleteObject, GetDC, GetTextExtentPoint32W, HGDIOBJ, ReleaseDC, SelectObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let estimate = text.chars().count() as f64 * 7.0;
    let mut metrics = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: plain GDI calls on objects made and released here.
    unsafe {
        if SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            Some(&mut metrics as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_err()
        {
            return estimate;
        }
        let font = CreateFontIndirectW(&metrics.lfMenuFont);
        let dc = GetDC(None);
        let old = SelectObject(dc, HGDIOBJ(font.0));
        let mut size = Default::default();
        let ok = GetTextExtentPoint32W(dc, &wide, &mut size).as_bool();
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(font.0));
        ReleaseDC(None, dc);
        // The font is sized for the system's scale.
        if ok { size.cx as f64 / window.scale_factor() } else { estimate }
    }
}

/// macOS menus use the 14 point system font, whose characters average
/// about 7.5 points wide in a path.
#[cfg(target_os = "macos")]
pub fn text_width(_window: &Window, text: &str) -> f64 {
    text.chars().count() as f64 * 7.5
}

/// Gives the Linux menu bar dark colours, matching the toolbar, while doqup
/// is in dark mode. The bar sits on the window's background, which dark mode
/// paints dark, but a GTK theme without a dark variant (Greybird, say) still
/// draws its labels dark, leaving them unreadable. Menus that drop down keep
/// the theme's own look.
#[cfg(target_os = "linux")]
pub fn style_menu_bar(window: &Window, dark: bool) {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;

    const CLASS: &str = "doqup-dark";
    // Child combinators only: GTK parents each drop-down menu under its item
    // in the bar, so a looser selector would recolour the menus too.
    const CSS: &str = "\
        window.doqup-dark menubar { background-color: #151b23; background-image: none; box-shadow: none; }\
        window.doqup-dark menubar > menuitem > box > label { color: #e6edf3; }\
        window.doqup-dark menubar > menuitem:hover { background-color: #3d444d; }\
        window.doqup-dark menubar > menuitem:backdrop > box > label { color: #9198a1; }";

    thread_local!(static INSTALLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if !INSTALLED.replace(true) {
        let provider = gtk::CssProvider::new();
        if provider.load_from_data(CSS.as_bytes()).is_ok()
            && let Some(screen) = gtk::gdk::Screen::default()
        {
            gtk::StyleContext::add_provider_for_screen(&screen, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
    }
    let style = window.gtk_window().style_context();
    if dark {
        style.add_class(CLASS);
    } else {
        style.remove_class(CLASS);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn style_menu_bar(_window: &Window, _dark: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: u64, items: Vec<Entry>) -> Entry {
        Entry::Folder { id, name: format!("f{id}"), items }
    }

    /// f1 holds f2 (which holds f3) and f4; f5 holds only a bookmark.
    fn entries() -> Vec<Entry> {
        let bookmark = |id| Entry::Bookmark { id, label: format!("b{id}") };
        vec![
            bookmark(9),
            folder(1, vec![bookmark(8), folder(2, vec![folder(3, vec![])]), folder(4, vec![])]),
            folder(5, vec![bookmark(7)]),
        ]
    }

    #[test]
    fn add_clicks_are_the_folders_with_folders_in_them() {
        let sub = |pos, cmd: &str, subs| Click { pos, cmd: cmd.into(), subs };
        assert_eq!(
            add_clicks(&entries(), BOOKMARK_ADD_IN, 2),
            [sub(2, "bookmark_add_in:1", vec![sub(2, "bookmark_add_in:2", vec![])])],
            "only folders with folders in them are submenus"
        );
    }

    // muda makes menus only on the main thread on macOS, and tests run on
    // others.
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn add_menu_lists_folders_and_their_clicks() {
        let entries = entries();
        let menu = Submenu::new("Add", true);
        let clicks = add_menu(&menu, &entries, BOOKMARK_ADD, BOOKMARK_ADD_IN, None);
        let ids: Vec<String> = menu.items().iter().map(|i| i.id().0.clone()).collect();
        // Top Level, a separator, f1 (a submenu, so its own id), f5.
        assert_eq!(ids.len(), 4);
        assert_eq!(ids[0], BOOKMARK_ADD);
        assert_eq!(ids[3], "bookmark_add_in:5");
        let f1 = menu.items()[2].as_submenu().unwrap().items();
        let f1_ids: Vec<String> = f1.iter().map(|i| i.id().0.clone()).collect();
        assert_eq!(f1_ids[0], "bookmark_add_in:1", "a folder's submenu starts with the folder itself");
        assert_eq!(f1_ids[3], "bookmark_add_in:4");
        let sub = |pos, cmd: &str, subs| Click { pos, cmd: cmd.into(), subs };
        assert_eq!(
            clicks,
            [sub(2, "bookmark_add_in:1", vec![sub(2, "bookmark_add_in:2", vec![])])],
            "only folders with folders in them are submenus"
        );
    }
}
