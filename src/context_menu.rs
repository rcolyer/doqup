//! The web view's own right-click menu, as a viewer needs it.
//!
//! Links lose "Download Linked File": a viewer has nowhere to download to,
//! and the file is usually local anyway. Images lose "Open Image in New
//! Window", which would open a window for the bare image.
//!
//! On Linux, "Save Image As" and "Copy Image" of an image that is a file or
//! a `data:` address are doqup's own. WebKitGTK cannot download from
//! doqup's own scheme, and its copy offers the image's address alongside
//! the picture, which other programs paste instead of the picture.

#[cfg(not(target_os = "windows"))]
use std::path::{Path, PathBuf};

use wry::WebView;

#[cfg(target_os = "linux")]
pub fn adjust(webview: &WebView, toast: impl Fn(String, bool) + 'static) {
    use std::rc::Rc;

    use gtk::gio;
    use gtk::prelude::*;
    use webkit2gtk::{
        ContextMenuAction, ContextMenuExt, ContextMenuItem, ContextMenuItemExt, HitTestResultExt, WebViewExt,
    };
    use wry::WebViewExtUnix;

    let toast = Rc::new(toast);
    webview.webview().connect_context_menu(move |view, menu, _, hit| {
        let image = hit.context_is_image().then(|| hit.image_uri()).flatten().and_then(|uri| Image::of(&uri));
        for item in menu.items() {
            let action = item.stock_action();
            if matches!(action, ContextMenuAction::DownloadLinkToDisk | ContextMenuAction::OpenImageInNewWindow) {
                menu.remove(&item);
                continue;
            }
            let Some(image) = &image else { continue };
            let (label, act): (&str, MenuAction) = match action {
                ContextMenuAction::DownloadImageToDisk => ("Save Image As", save),
                ContextMenuAction::CopyImageToClipboard => ("Copy Image", copy),
                _ => continue,
            };
            let gaction = gio::SimpleAction::new(&format!("doqup-{}", label.replace(' ', "-").to_lowercase()), None);
            let (image, view, toast) = (image.clone(), view.clone(), toast.clone());
            gaction.connect_activate(move |_, _| {
                if let Some((text, error)) = act(view.upcast_ref(), &image) {
                    toast(text, error);
                }
            });
            let position = menu.items().iter().position(|i| i == &item).unwrap_or(0);
            menu.insert(&ContextMenuItem::from_gaction(&gaction, label, None), position as i32);
            menu.remove(&item);
        }
        // Show the menu.
        false
    });
}

/// What one of doqup's own items does with an image, in the web view: the
/// message to show, if any.
#[cfg(target_os = "linux")]
type MenuAction = fn(&gtk::Widget, &Image) -> Option<(String, bool)>;

/// An image of the document that doqup saves and copies itself.
#[cfg(target_os = "linux")]
#[derive(Clone)]
enum Image {
    File(PathBuf),
    /// A `data:` address: its type and its bytes.
    Data(String, Vec<u8>),
}

#[cfg(target_os = "linux")]
impl Image {
    fn of(uri: &str) -> Option<Image> {
        if let Some((path, _)) = crate::serve::file_for_url(uri) {
            return Some(Image::File(path));
        }
        let (mime, bytes) = data_bytes(uri)?;
        Some(Image::Data(mime, bytes))
    }
}

/// The type and the bytes of a `data:` address.
#[cfg(target_os = "linux")]
fn data_bytes(uri: &str) -> Option<(String, Vec<u8>)> {
    let (meta, payload) = uri.strip_prefix("data:")?.split_once(',')?;
    let mut parts = meta.split(';');
    let mime = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let raw = crate::serve::percent_decode_bytes(payload);
    let bytes = if parts.any(|p| p.trim().eq_ignore_ascii_case("base64")) {
        gtk::glib::base64_decode(std::str::from_utf8(&raw).ok()?)
    } else {
        raw
    };
    Some((mime, bytes))
}

#[cfg(target_os = "linux")]
fn save(view: &gtk::Widget, image: &Image) -> Option<(String, bool)> {
    use gtk::prelude::*;

    let parent = view.toplevel()?.downcast::<gtk::Window>().ok()?;
    let name = match image {
        Image::File(path) => path.file_name().map_or_else(|| "image".into(), |n| n.to_string_lossy().into_owned()),
        Image::Data(mime, _) => name_for_type(mime),
    };
    let target = ask_where(&parent, &name)?;
    let result = match image {
        // Saving a file over itself would empty it.
        Image::File(path) if same_file(path, &target) => Ok(()),
        Image::File(path) => std::fs::copy(path, &target).map(|_| ()),
        Image::Data(_, bytes) => std::fs::write(&target, bytes),
    };
    Some(match result {
        Ok(()) => (format!("Saved {}", target.display()), false),
        Err(e) => (format!("Cannot save {}: {e}", target.display()), true),
    })
}

#[cfg(target_os = "linux")]
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Puts the picture alone on the clipboard.
#[cfg(target_os = "linux")]
fn copy(_view: &gtk::Widget, image: &Image) -> Option<(String, bool)> {
    use gtk::gdk_pixbuf::{Pixbuf, PixbufLoader};
    use gtk::prelude::*;

    let pixbuf = match image {
        Image::File(path) => Pixbuf::from_file(path),
        Image::Data(_, bytes) => {
            let loader = PixbufLoader::new();
            loader.write(bytes).and_then(|()| loader.close()).and_then(|()| {
                loader.pixbuf().ok_or_else(|| gtk::glib::Error::new(gtk::glib::FileError::Inval, "no image"))
            })
        }
    };
    match pixbuf {
        Ok(pixbuf) => {
            gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_image(&pixbuf);
            None
        }
        Err(e) => Some((format!("Cannot copy the image: {e}"), true)),
    }
}

/// Asks where to save an image named `name`, starting in the folder saved
/// to last, else the downloads folder.
#[cfg(target_os = "linux")]
pub fn ask_where(parent: &impl gtk::glib::object::IsA<gtk::Window>, name: &str) -> Option<PathBuf> {
    remember_folder(crate::dialogs::save_image(parent, &last_folder().join(name)))
}

#[cfg(target_os = "macos")]
pub fn ask_where(name: &str) -> Option<PathBuf> {
    remember_folder(crate::dialogs::save_image(&last_folder().join(name)))
}

#[cfg(not(target_os = "windows"))]
thread_local! {
    static LAST_FOLDER: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(not(target_os = "windows"))]
fn last_folder() -> PathBuf {
    LAST_FOLDER.with_borrow(|f| f.clone()).or_else(dirs::download_dir).or_else(dirs::home_dir).unwrap_or_default()
}

#[cfg(not(target_os = "windows"))]
fn remember_folder(chosen: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(dir) = chosen.as_deref().and_then(Path::parent) {
        LAST_FOLDER.set(Some(dir.to_path_buf()));
    }
    chosen
}

/// A file name for an image at `uri`: its own, or one from its type.
#[cfg(not(target_os = "windows"))]
pub fn image_name(uri: &str) -> String {
    if let Some(meta) = uri.strip_prefix("data:") {
        let mime = meta.split([';', ',']).next().unwrap_or("");
        return name_for_type(&mime.trim().to_ascii_lowercase());
    }
    let path = uri.split(['?', '#']).next().unwrap_or("");
    let after_host = path.split_once("://").map_or(path, |(_, rest)| rest.split_once('/').map_or("", |(_, p)| p));
    let last = after_host.rsplit('/').next().unwrap_or("");
    let name = String::from_utf8_lossy(&crate::serve::percent_decode_bytes(last)).replace(['/', '\\'], "_");
    if name.is_empty() { "image".into() } else { name }
}

#[cfg(not(target_os = "windows"))]
fn name_for_type(mime: &str) -> String {
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "image/webp" => "webp",
        "image/avif" => "avif",
        "image/bmp" => "bmp",
        "image/x-icon" | "image/vnd.microsoft.icon" => "ico",
        _ => return "image".into(),
    };
    format!("image.{ext}")
}

#[cfg(target_os = "windows")]
pub fn adjust(webview: &WebView, _toast: impl Fn(String, bool) + 'static) {
    use webview2_com::ContextMenuRequestedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_11;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows_core::{Interface, PWSTR};
    use wry::WebViewExtWindows;

    // Older runtimes keep their menu as it is.
    let Ok(core) = webview.webview().cast::<ICoreWebView2_11>() else { return };
    let handler = ContextMenuRequestedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else { return Ok(()) };
        unsafe {
            let items = args.MenuItems()?;
            let mut count = 0;
            items.Count(&mut count)?;
            for i in (0..count).rev() {
                let mut name = PWSTR::null();
                items.GetValueAtIndex(i)?.Name(&mut name)?;
                let save_link = name.to_string().is_ok_and(|n| n == "saveLinkAs");
                CoTaskMemFree(Some(name.0 as *const _));
                if save_link {
                    items.RemoveValueAtIndex(i)?;
                }
            }
        }
        Ok(())
    }));
    let mut token = 0;
    let _ = unsafe { core.add_ContextMenuRequested(&handler, &mut token) };
}

#[cfg(target_os = "macos")]
pub fn adjust(_webview: &WebView, _toast: impl Fn(String, bool) + 'static) {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2_app_kit::{NSMenu, NSMenuDidBeginTrackingNotification, NSUserInterfaceItemIdentification};
    use objc2_foundation::{NSNotification, NSNotificationCenter, ns_string};

    // WKWebView offers no say in its menu, so hide the item as the menu opens.
    let block = RcBlock::new(|notification: NonNull<NSNotification>| {
        let Some(object) = (unsafe { notification.as_ref() }).object() else { return };
        let Ok(menu) = object.downcast::<NSMenu>() else { return };
        for item in menu.itemArray() {
            if item.identifier().is_some_and(|id| {
                &*id == ns_string!("WKMenuItemIdentifierDownloadLinkedFile")
                    || &*id == ns_string!("WKMenuItemIdentifierOpenImageInNewWindow")
            }) {
                item.setHidden(true);
            }
        }
    });
    // The center keeps the observer for as long as the program runs.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSMenuDidBeginTrackingNotification),
            None,
            None,
            &block,
        )
    };
}

#[cfg(all(test, not(target_os = "windows")))]
mod tests {
    use super::*;

    #[test]
    fn image_names() {
        assert_eq!(image_name("https://example.com/a/b%20c.png?x=1#y"), "b c.png");
        assert_eq!(image_name("https://example.com/"), "image");
        assert_eq!(image_name("https://example.com"), "image");
        assert_eq!(image_name("data:image/png;base64,AAAA"), "image.png");
        assert_eq!(image_name("data:image/svg+xml,%3Csvg%3E"), "image.svg");
        assert_eq!(image_name("data:,x"), "image");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn data_addresses() {
        assert_eq!(data_bytes("data:image/png;base64,aGk="), Some(("image/png".into(), b"hi".to_vec())));
        assert_eq!(data_bytes("data:image/svg+xml,%3Csvg%3E"), Some(("image/svg+xml".into(), b"<svg>".to_vec())));
        assert_eq!(data_bytes("data:Image/PNG;charset=x;BASE64,aGk="), Some(("image/png".into(), b"hi".to_vec())));
        assert_eq!(data_bytes("https://example.com/a.png"), None);
    }
}
