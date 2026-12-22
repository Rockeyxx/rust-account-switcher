use std::{env, io};

fn main() -> io::Result<()> {
    slint_build::compile("ui/app.slint").expect("the window files are valid");
    println!("cargo:rerun-if-changed=assets/raswitcher.ico");
    println!("cargo:rerun-if-changed=assets/raswitcher.manifest");
    // `cfg(windows)` would mean the PC that builds the app.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set("ProductName", "RASwitcher")
            .set("FileDescription", "RASwitcher")
            .set("LegalCopyright", "Free software under GPL-3.0")
            .set_icon("assets/raswitcher.ico")
            .set_manifest_file("assets/raswitcher.manifest")
            .compile()?;
    }
    Ok(())
}
