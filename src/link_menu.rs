//! The web view's own right-click menu on links, less "Download Linked File":
//! a viewer has nowhere to download to, and the file is usually local anyway.

use wry::WebView;

#[cfg(target_os = "linux")]
pub fn remove_download(webview: &WebView) {
    use webkit2gtk::{ContextMenuAction, ContextMenuExt, ContextMenuItemExt, WebViewExt};
    use wry::WebViewExtUnix;

    webview.webview().connect_context_menu(|_, menu, _, _| {
        for item in menu.items() {
            if item.stock_action() == ContextMenuAction::DownloadLinkToDisk {
                menu.remove(&item);
            }
        }
        // Show the menu.
        false
    });
}

#[cfg(target_os = "windows")]
pub fn remove_download(webview: &WebView) {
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
pub fn remove_download(_webview: &WebView) {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2_app_kit::{NSMenu, NSMenuDidBeginTrackingNotification, NSUserInterfaceItemIdentification};
    use objc2_foundation::{NSNotification, NSNotificationCenter, ns_string};

    // WKWebView offers no say in its menu, so hide the item as the menu opens.
    let block = RcBlock::new(|notification: NonNull<NSNotification>| {
        let Some(object) = (unsafe { notification.as_ref() }).object() else { return };
        let Ok(menu) = object.downcast::<NSMenu>() else { return };
        for item in menu.itemArray() {
            if item.identifier().is_some_and(|id| &*id == ns_string!("WKMenuItemIdentifierDownloadLinkedFile")) {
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
