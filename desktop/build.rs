//! Passes the Telegram API keys from the git-ignored secrets.properties to the build, and the icon to Windows.

fn main() {
    let path = "../secrets.properties";
    println!("cargo:rerun-if-changed={path}");
    let text = std::fs::read_to_string(path).unwrap_or_default();
    for (name, variable) in [("api_id", "TELELINK_API_ID"), ("api_hash", "TELELINK_API_HASH")] {
        let value = text
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == name)
            .map_or("", |(_, v)| v.trim());
        println!("cargo:rustc-env={variable}={value}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../assets/brand/icon.ico");
        let mut about = winresource::WindowsResource::new();
        about.set_icon("../assets/brand/icon.ico").set("FileDescription", "TeleLink").set("ProductName", "TeleLink");
        if let Err(e) = about.compile() {
            println!("cargo:warning=The app icon was not added: {e}");
        }
    }
}
