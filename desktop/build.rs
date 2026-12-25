//! Gives the Windows program its icon and name.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../assets/brand/icon.ico");
        let mut about = winresource::WindowsResource::new();
        about.set_icon("../assets/brand/icon.ico");
        // What Windows shows in the file's properties, in Task Manager and when it asks for permission.
        for (name, value) in [
            ("FileDescription", "TeleLink"),
            ("ProductName", "TeleLink"),
            ("CompanyName", "Ruchira Edirisinghe"),
            ("LegalCopyright", "Copyright (C) 2026 Ruchira Edirisinghe. GPL-3.0-or-later."),
            ("InternalName", "telelink"),
            ("OriginalFilename", "telelink.exe"),
            ("Comments", "An independent app that uses the Telegram API. It is not made by Telegram."),
        ] {
            about.set(name, value);
        }
        if let Err(e) = about.compile() {
            println!("cargo:warning=The app icon was not added: {e}");
        }
    }
}
