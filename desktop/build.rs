//! Gives the Windows program its icon and name.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../assets/brand/icon.ico");
        let mut about = winresource::WindowsResource::new();
        about.set_icon("../assets/brand/icon.ico").set("FileDescription", "TeleLink").set("ProductName", "TeleLink");
        if let Err(e) = about.compile() {
            println!("cargo:warning=The app icon was not added: {e}");
        }
    }
}
