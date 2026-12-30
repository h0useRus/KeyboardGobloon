fn main() {
    println!("cargo:rerun-if-env-changed=KEYBOARD_GOBLOON_VERSION");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("KEYBOARD_GOBLOON_VERSION")
            .or_else(|_| std::env::var("CARGO_PKG_VERSION"))
            .unwrap_or_default();
        let icon = "../../assets/icon/KeyboardGobloon.ico";
        println!("cargo:rerun-if-changed={icon}");
        let mut res = winresource::WindowsResource::new();
        res.set_icon(icon)
            .set("ProductName", "Keyboard Gobloon")
            // Windows names the program that uses the microphone by this.
            .set("FileDescription", "Keyboard Gobloon Voice Typing")
            .set("InternalName", "KeyboardGobloonVoice")
            .set("OriginalFilename", "KeyboardGobloonVoice.exe")
            .set("CompanyName", "Denis Ibragimov")
            .set(
                "LegalCopyright",
                "Copyright (c) 2026 Denis Ibragimov. GPL 3.0 or later.",
            )
            .set("ProductVersion", &version);
        res.compile().expect("failed to embed Windows resources");
    }
}
