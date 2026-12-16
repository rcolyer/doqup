//! The native menu bar.

#[cfg(not(target_os = "linux"))]
use muda::AboutMetadata;
use muda::accelerator::Accelerator;
use muda::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tao::window::Window;

use crate::render::Flavor;

pub const OPEN: &str = "open";
pub const RELOAD: &str = "reload";
pub const EDIT: &str = "edit";
pub const PREFERENCES: &str = "preferences";
#[cfg(target_os = "linux")]
pub const ABOUT: &str = "about";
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

pub struct AppMenu {
    menu: Menu,
    pub gfm: CheckMenuItem,
    pub pandoc: CheckMenuItem,
    pub extra: CheckMenuItem,
    pub dark: CheckMenuItem,
}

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

        let edit = Submenu::with_items(
            "&Edit",
            true,
            &[
                &PredefinedMenuItem::copy(None),
                &PredefinedMenuItem::select_all(None),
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
        menu.append_items(&[&file, &edit, &view]).unwrap();

        #[cfg(not(target_os = "macos"))]
        menu.append(&Submenu::with_items("&Help", true, &[&about()]).unwrap()).unwrap();

        AppMenu { menu, gfm, pandoc, extra, dark: dark_item }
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
        }
    }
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
