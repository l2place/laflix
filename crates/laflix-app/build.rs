fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
        let numeric = format!("{}.0", version);
        res.set("ProductName", "LAFLIX");
        res.set(
            "FileDescription",
            "LAFLIX - local-first cinematic streaming shell",
        );
        res.set("ProductVersion", &version);
        res.set("FileVersion", &numeric);
        res.set("LegalCopyright", "MIT License");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Windows resources were not embedded: {err}");
        }
    }
}
