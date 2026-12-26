//! Gives the Windows program its icon and name, and links what calls need on a Mac.

fn main() {
    let is = |name: &str, value: &str| std::env::var(name).as_deref() == Ok(value);
    // The same list as in Cargo.toml: NTgCalls does not exist for these.
    let intel = is("CARGO_CFG_TARGET_ARCH", "x86_64");
    println!("cargo:rustc-check-cfg=cfg(calls)");
    if !(is("CARGO_CFG_TARGET_OS", "macos") && intel || is("CARGO_CFG_TARGET_OS", "windows") && !intel) {
        println!("cargo:rustc-cfg=calls");
    }
    if is("CARGO_CFG_TARGET_OS", "macos") && is("CARGO_CFG_TARGET_ARCH", "aarch64") {
        // WebRTC adds methods to Apple's own classes. The linker drops them without this, and calls crash.
        println!("cargo:rustc-link-arg=-ObjC");
        for framework in ["QuartzCore", "Metal", "MetalKit", "OpenGL"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        println!("cargo:rustc-link-lib=dylib=iconv");
    }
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
