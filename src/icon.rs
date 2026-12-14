//! doqup's icon (`assets/icons`, made from the logo by
//! `scripts/make-icons.sh`): for the window, the About window, and on
//! macOS the Dock.

const ICON_256: &[u8] = include_bytes!("../assets/icons/doqup-256.png");
const ICON_128: &[u8] = include_bytes!("../assets/icons/doqup-128.png");

/// Decodes a PNG into 8-bit RGBA pixels, with its width and height.
fn decode(png_bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.as_chunks::<2>().0.iter().flat_map(|&[l, a]| [l, l, l, a]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some((rgba, info.width, info.height))
}

/// The window's icon (title bar, taskbar, window switcher).
pub fn window_icon() -> Option<tao::window::Icon> {
    let (rgba, w, h) = decode(ICON_256)?;
    tao::window::Icon::from_rgba(rgba, w, h).ok()
}

/// The logo in the About window.
#[cfg(not(target_os = "linux"))]
pub fn about_logo() -> Option<muda::Icon> {
    let (rgba, w, h) = decode(ICON_128)?;
    muda::Icon::from_rgba(rgba, w, h).ok()
}

/// The logo in the About window (Linux, where doqup draws its own).
#[cfg(target_os = "linux")]
pub fn about_logo() -> Option<gtk::gdk_pixbuf::Pixbuf> {
    let (rgba, w, h) = decode(ICON_128)?;
    let bytes = gtk::glib::Bytes::from_owned(rgba);
    let (w, h) = (i32::try_from(w).ok()?, i32::try_from(h).ok()?);
    Some(gtk::gdk_pixbuf::Pixbuf::from_bytes(&bytes, gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, w, h, w * 4))
}

/// macOS: the Dock and app switcher icon. A bare binary has no bundle
/// icon, so it is set at launch.
#[cfg(target_os = "macos")]
pub fn set_app_icon() {
    use objc2::AnyThread;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else { return };
    let data = NSData::with_bytes(include_bytes!("../assets/icons/doqup-512.png"));
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_decode() {
        let (rgba, w, h) = decode(ICON_256).unwrap();
        assert_eq!((w, h, rgba.len()), (256, 256, 256 * 256 * 4));
        assert!(window_icon().is_some());
    }
}
