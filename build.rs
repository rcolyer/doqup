// Gives the Windows executable doqup's icon, as Explorer and the taskbar
// show it. Elsewhere this does nothing.

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/doqup.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icons/doqup.ico");
    // Without the Windows resource compiler (a cross build, say) the
    // program still builds, just without the icon in the .exe.
    if let Err(e) = res.compile() {
        println!("cargo:warning=no icon in the .exe: cannot compile the Windows resources: {e}");
    }
}
