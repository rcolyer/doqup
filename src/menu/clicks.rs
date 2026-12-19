//! Clicks on submenus themselves. A submenu shows its items when clicked,
//! and muda reports nothing; doqup's Add and Add and Track submenus should
//! still add when clicked themselves, as they do when they are plain items
//! (see `AppMenu::set_bookmarks`). Linux and Windows allow this; on macOS a
//! submenu cannot be clicked, so the item at the top of each is the way.

use std::sync::{Arc, OnceLock};

use muda::{Menu, MenuEvent};
use tao::window::Window;

use super::Click;

/// Where the Bookmarks menu is in the menu bar: after File and Edit.
#[cfg(any(target_os = "linux", target_os = "windows"))]
const BOOKMARKS_POS: usize = 2;

type Handler = Arc<dyn Fn(MenuEvent) + Send + Sync>;

static HANDLER: OnceLock<Handler> = OnceLock::new();

/// Who hears of these clicks: the same as muda's menu events.
pub fn set_handler(handler: Handler) {
    let _ = HANDLER.set(handler);
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn emit(cmd: &str) {
    if let Some(h) = HANDLER.get() {
        h(MenuEvent { id: muda::MenuId(cmd.to_string()) });
    }
}

/// Makes `clicks`, in the Bookmarks menu as it is now, run their commands.
#[cfg(target_os = "linux")]
pub fn set(menu: &Menu, window: &Window, clicks: &[Click]) {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;

    fn hook(menu: &gtk::Menu, clicks: &[Click], bar: &gtk::MenuBar) {
        let children = menu.children();
        let mut items = Vec::new();
        for click in clicks {
            let Some(item) = children.get(click.pos).and_then(|w| w.clone().downcast::<gtk::MenuItem>().ok()) else {
                continue;
            };
            if let Some(sub) = item.submenu().and_then(|m| m.downcast::<gtk::Menu>().ok()) {
                hook(&sub, &click.subs, bar);
            }
            items.push((item, click.cmd.clone()));
        }
        if items.is_empty() {
            return;
        }
        // The menu, not the item, hears the click.
        let bar = bar.clone();
        menu.connect_button_release_event(move |_, event| {
            if event.button() != 1 {
                return gtk::glib::Propagation::Proceed;
            }
            let (x, y) = event.root();
            let over = |item: &gtk::MenuItem| {
                let Some((_, ox, oy)) = item.window().map(|w| w.origin()) else { return false };
                let a = item.allocation();
                let (x, y) = (x - ox as f64 - a.x() as f64, y - oy as f64 - a.y() as f64);
                (0.0..a.width() as f64).contains(&x) && (0.0..a.height() as f64).contains(&y)
            };
            match items.iter().find(|(item, _)| over(item)) {
                Some((_, cmd)) => {
                    bar.deactivate();
                    emit(cmd);
                    gtk::glib::Propagation::Stop
                }
                None => gtk::glib::Propagation::Proceed,
            }
        });
    }

    let Some(bar) = menu.clone().gtk_menubar_for_gtk_window(window.gtk_window()) else { return };
    let bookmarks = bar.children().get(BOOKMARKS_POS).and_then(|w| w.clone().downcast::<gtk::MenuItem>().ok());
    if let Some(sub) = bookmarks.and_then(|i| i.submenu()).and_then(|m| m.downcast::<gtk::Menu>().ok()) {
        hook(&sub, clicks, &bar);
    }
}

#[cfg(target_os = "windows")]
mod win {
    use std::cell::RefCell;

    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, EndMenu, GetMenu, GetSubMenu, HHOOK, HMENU, MN_GETHMENU, MSG, MSGF_MENU, MenuItemFromPoint,
        SendMessageW, SetWindowsHookExW, WH_MSGFILTER, WM_LBUTTONUP, WindowFromPoint,
    };

    use super::super::Click;

    /// A submenu to click: item `pos` of the menu `parent`.
    pub struct Target {
        pub parent: isize,
        pub pos: i32,
        pub depth: usize,
        pub cmd: String,
    }

    thread_local! {
        pub static TARGETS: RefCell<Vec<Target>> = const { RefCell::new(Vec::new()) };
        static HOOK: RefCell<Option<HHOOK>> = const { RefCell::new(None) };
    }

    fn collect(menu: HMENU, clicks: &[Click], depth: usize, out: &mut Vec<Target>) {
        for click in clicks {
            out.push(Target { parent: menu.0 as isize, pos: click.pos as i32, depth, cmd: click.cmd.clone() });
            // SAFETY: a lookup in a menu that exists.
            let sub = unsafe { GetSubMenu(menu, click.pos as i32) };
            if !sub.is_invalid() {
                collect(sub, &click.subs, depth + 1, out);
            }
        }
    }

    pub fn set(hwnd: isize, clicks: &[Click]) {
        // SAFETY: lookups in the window's own menu bar.
        let bookmarks = unsafe { GetSubMenu(GetMenu(HWND(hwnd as _)), super::BOOKMARKS_POS as i32) };
        let mut targets = Vec::new();
        if !bookmarks.is_invalid() {
            collect(bookmarks, clicks, 0, &mut targets);
        }
        // The innermost first, should menus overlap.
        targets.sort_by_key(|t| std::cmp::Reverse(t.depth));
        TARGETS.with(|t| *t.borrow_mut() = targets);
        HOOK.with(|h| {
            if h.borrow().is_none() {
                // SAFETY: a hook on this thread's menus, for the life of the app.
                *h.borrow_mut() =
                    unsafe { SetWindowsHookExW(WH_MSGFILTER, Some(filter), None, GetCurrentThreadId()) }.ok();
            }
        });
    }

    /// Sees each message of a menu's loop; a left click released on one of
    /// the targets closes the menu and runs its command.
    unsafe extern "system" fn filter(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == MSGF_MENU as i32 {
            // SAFETY: for MSGF_MENU, lparam is the message.
            let msg = unsafe { &*(lparam.0 as *const MSG) };
            if msg.message == WM_LBUTTONUP {
                // SAFETY: asks the menu window under the pointer which menu it shows.
                let shown = unsafe {
                    let under = WindowFromPoint(msg.pt);
                    HMENU(SendMessageW(under, MN_GETHMENU, None, None).0 as _)
                };
                let hit = TARGETS.with(|t| {
                    t.borrow()
                        .iter()
                        .filter(|t| t.parent == shown.0 as isize)
                        // SAFETY: a lookup in a menu on screen.
                        .find(|t| unsafe { MenuItemFromPoint(None, shown, msg.pt) } == t.pos)
                        .map(|t| t.cmd.clone())
                });
                if let Some(cmd) = hit {
                    // SAFETY: ends the menu loop this message is from.
                    let _ = unsafe { EndMenu() };
                    super::emit(&cmd);
                    return LRESULT(1);
                }
            }
        }
        // SAFETY: passes the message on.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

#[cfg(target_os = "windows")]
pub fn set(_menu: &Menu, window: &Window, clicks: &[Click]) {
    use tao::platform::windows::WindowExtWindows;
    win::set(window.hwnd(), clicks);
}

#[cfg(target_os = "macos")]
pub fn set(_menu: &Menu, _window: &Window, _clicks: &[Click]) {}
