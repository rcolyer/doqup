//! PDF export through each platform's own web view printing, so the PDF is
//! paginated exactly as a print would be (print stylesheet, rendered math,
//! highlighted code).
//!
//! `export` returns at once; `done` is called on the main thread when the file
//! is written or the export failed.

use std::path::Path;

use tao::window::Window;
use wry::WebView;

pub type Done = Box<dyn FnOnce(Result<(), String>)>;

/// Page margins in millimetres: top, right, bottom, left. Given to the
/// platform's print settings, because WebKit lays pages out inside those
/// and ignores the stylesheet's `@page` margins; the stylesheet states the
/// same values for engines that do use them.
pub const MARGINS_MM: [f64; 4] = [18.0, 16.0, 18.0, 16.0];

/// The page setup for printing and export on Linux: the locale's default
/// paper with doqup's margins.
#[cfg(target_os = "linux")]
fn page_setup() -> gtk::PageSetup {
    let setup = gtk::PageSetup::new();
    setup.set_paper_size(&gtk::PaperSize::new(None));
    let [top, right, bottom, left] = MARGINS_MM;
    setup.set_top_margin(top, gtk::Unit::Mm);
    setup.set_right_margin(right, gtk::Unit::Mm);
    setup.set_bottom_margin(bottom, gtk::Unit::Mm);
    setup.set_left_margin(left, gtk::Unit::Mm);
    setup
}

/// Opens the print dialog, with doqup's margins.
#[cfg(target_os = "linux")]
pub fn print(webview: &WebView, window: &Window) -> Result<(), String> {
    use tao::platform::unix::WindowExtUnix;
    use webkit2gtk::PrintOperationExt;
    use wry::WebViewExtUnix;

    let op = webkit2gtk::PrintOperation::new(&webview.webview());
    op.set_page_setup(&page_setup());
    op.run_dialog(Some(window.gtk_window()));
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn print(webview: &WebView, _window: &Window) -> Result<(), String> {
    webview.print().map_err(|e| e.to_string())
}

/// Exports with the document's links marked (see `pdfLinks` in app.js),
/// then makes the marks the PDF's links.
#[cfg(target_os = "linux")]
pub fn export(webview: &WebView, _window: &Window, path: &Path, done: Done) {
    use wry::WebViewExtUnix;

    use webkit2gtk::WebViewExt;

    let view = webview.webview();
    let printed = view.clone();
    let path = path.to_path_buf();
    // Deprecated for a call that needs WebKitGTK 2.40.
    #[allow(deprecated)]
    view.run_javascript("JSON.stringify(doqup.pdfLinks(true))", None::<&gtk::gio::Cancellable>, move |result| {
        // Without its links, the PDF is still worth having.
        let json = result.ok().and_then(|r| r.js_value()).map(|v| v.to_string());
        let links = json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        let target = path.clone();
        print_to(
            &printed,
            &target,
            Box::new(move |result| done(result.and_then(|()| crate::pdf_links::add(&path, &links)))),
        );
    });
}

#[cfg(target_os = "linux")]
fn print_to(view: &webkit2gtk::WebView, path: &Path, done: Done) {
    use std::cell::RefCell;
    use std::rc::Rc;

    use webkit2gtk::PrintOperationExt;

    let uri = match gtk::glib::filename_to_uri(path, None) {
        Ok(uri) => uri,
        Err(e) => return done(Err(e.to_string())),
    };
    let settings = gtk::PrintSettings::new();
    settings.set_printer("Print to File");
    settings.set(gtk::PRINT_SETTINGS_OUTPUT_FILE_FORMAT, Some("pdf"));
    settings.set(gtk::PRINT_SETTINGS_OUTPUT_URI, Some(uri.as_str()));

    let op = webkit2gtk::PrintOperation::new(view);
    op.set_print_settings(&settings);
    op.set_page_setup(&page_setup());

    let done = Rc::new(RefCell::new(Some(done)));
    let failed = Rc::new(RefCell::new(false));
    {
        let done = done.clone();
        let failed = failed.clone();
        op.connect_failed(move |_, err| {
            *failed.borrow_mut() = true;
            if let Some(done) = done.borrow_mut().take() {
                done(Err(err.to_string()));
            }
        });
    }
    op.connect_finished(move |_| {
        if !*failed.borrow()
            && let Some(done) = done.borrow_mut().take()
        {
            done(Ok(()));
        }
    });
    op.print();
}

#[cfg(target_os = "windows")]
pub fn export(webview: &WebView, _window: &Window, path: &Path, done: Done) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, ICoreWebView2_7, ICoreWebView2Environment6, ICoreWebView2PrintSettings,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows_core::{HSTRING, Interface};
    use wry::WebViewExtWindows;

    use std::cell::RefCell;
    use std::rc::Rc;

    let core = webview.webview();
    let wv7: ICoreWebView2_7 = match core.cast() {
        Ok(wv7) => wv7,
        Err(e) => return done(Err(format!("this WebView2 runtime cannot export PDF ({})", e.message()))),
    };
    // No browser header and footer (URL, date, page numbers) in the PDF.
    let settings: Option<ICoreWebView2PrintSettings> = (|| -> windows_core::Result<_> {
        let wv2: ICoreWebView2_2 = core.cast()?;
        let env: ICoreWebView2Environment6 = unsafe { wv2.Environment()? }.cast()?;
        let s = unsafe { env.CreatePrintSettings()? };
        unsafe {
            s.SetShouldPrintHeaderAndFooter(false)?;
            s.SetShouldPrintBackgrounds(true)?;
            let [top, right, bottom, left] = MARGINS_MM.map(|mm| mm / 25.4);
            s.SetMarginTop(top)?;
            s.SetMarginRight(right)?;
            s.SetMarginBottom(bottom)?;
            s.SetMarginLeft(left)?;
        }
        Ok(s)
    })()
    .ok();

    let done = Rc::new(RefCell::new(Some(done)));
    let handler_done = done.clone();
    let handler = PrintToPdfCompletedHandler::create(Box::new(move |hr, ok| {
        if let Some(done) = handler_done.borrow_mut().take() {
            done(match (hr, ok) {
                (Ok(()), true) => Ok(()),
                (Err(e), _) => Err(e.message()),
                (Ok(()), false) => Err("WebView2 could not write the PDF".into()),
            });
        }
        Ok(())
    }));
    let file = HSTRING::from(path.as_os_str());
    if let Err(e) = unsafe { wv7.PrintToPdf(&file, settings.as_ref(), &handler) }
        && let Some(done) = done.borrow_mut().take()
    {
        done(Err(e.message()));
    }
}

#[cfg(target_os = "macos")]
pub fn export(webview: &WebView, _window: &Window, path: &Path, done: Done) {
    mac::export(webview, path, done)
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::path::Path;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool, NSObject};
    use objc2::{AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, sel};
    use objc2_app_kit::{NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob};
    use objc2_foundation::{NSCopying, NSURL};
    use wry::{WebView, WebViewExtMacOS};

    use super::Done;

    pub struct Ivars {
        done: RefCell<Option<Done>>,
    }

    define_class!(
        // Receives the end of the print operation.
        #[unsafe(super(NSObject))]
        #[name = "DoqupPdfExportDelegate"]
        #[ivars = Ivars]
        struct ExportDelegate;

        impl ExportDelegate {
            #[unsafe(method(printOperationDidRun:success:contextInfo:))]
            fn did_run(&self, _op: &NSPrintOperation, success: Bool, _ctx: *mut c_void) {
                if let Some(done) = self.ivars().done.borrow_mut().take() {
                    done(if success.as_bool() { Ok(()) } else { Err("the print system could not write the PDF".into()) });
                }
                // Release the reference kept for the operation (see `export`).
                unsafe {
                    let this: *const Self = self;
                    Retained::from_raw(this as *mut Self);
                }
            }
        }
    );

    pub fn export(webview: &WebView, path: &Path, done: Done) {
        let Some(_mtm) = MainThreadMarker::new() else {
            return done(Err("PDF export must run on the main thread".into()));
        };
        let wk = webview.webview();
        let Some(window) = wk.window() else {
            return done(Err("the document has no window".into()));
        };
        let url = NSURL::from_file_path(path);
        let Some(url) = url else {
            return done(Err(format!("not a usable file path: {}", path.display())));
        };

        let info: Retained<NSPrintInfo> = NSPrintInfo::sharedPrintInfo().copy();
        unsafe {
            info.setJobDisposition(NSPrintSaveJob);
            let [top, right, bottom, left] = super::MARGINS_MM.map(|mm| mm * 72.0 / 25.4);
            info.setTopMargin(top);
            info.setRightMargin(right);
            info.setBottomMargin(bottom);
            info.setLeftMargin(left);
            let dict = info.dictionary();
            let url_obj: &AnyObject = &url;
            dict.insert(NSPrintJobSavingURL, url_obj);
        }

        let op = unsafe { wk.printOperationWithPrintInfo(&info) };
        op.setShowsPrintPanel(false);
        op.setShowsProgressPanel(false);
        // WKWebView's print view has a zero frame until given one; without it
        // the pages come out blank.
        if let Some(view) = op.view() {
            view.setFrame(wk.bounds());
        }

        let delegate = ExportDelegate::alloc().set_ivars(Ivars { done: RefCell::new(Some(done)) });
        let delegate: Retained<ExportDelegate> = unsafe { msg_send![super(delegate), init] };
        // Kept alive until `did_run` releases it.
        let delegate_ptr = Retained::into_raw(delegate);
        unsafe {
            op.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &window,
                Some(&*(delegate_ptr as *const AnyObject)),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                std::ptr::null_mut(),
            );
        }
    }
}
