//! The About window on Linux: GTK's About dialog, made here rather than by
//! muda so that it can open large enough to read the license and be
//! resized.

use gtk::prelude::*;
use tao::platform::unix::WindowExtUnix;
use tao::window::Window;

use crate::menu::{LICENSE, copyright};

pub fn show(parent: &Window) {
    let dialog = gtk::AboutDialog::builder()
        .program_name("doqup")
        .version(env!("CARGO_PKG_VERSION"))
        .comments(env!("CARGO_PKG_DESCRIPTION"))
        .copyright(copyright())
        .license(LICENSE)
        .wrap_license(false)
        .modal(true)
        .resizable(true)
        .transient_for(parent.gtk_window())
        .window_position(gtk::WindowPosition::CenterOnParent)
        .default_width(640)
        .default_height(560)
        .build();
    if let Some(logo) = crate::icon::about_logo() {
        dialog.set_logo(Some(&logo));
    }
    dialog.run();
    unsafe { dialog.destroy() };
}
