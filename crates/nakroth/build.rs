fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        let ico = std::path::Path::new("../../assets/icon/nakroth.ico");
        if ico.exists() {
            res.set_icon(ico.to_str().unwrap());
        }
        res.set("ProductName", "Nakroth");
        res.set("FileDescription", "Nakroth AI-First GPU Code Editor");
        res.set("CompanyName", "Nakroth Engineering");
        res.set("LegalCopyright", "AGPL-3.0-only");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winres failed: {err}");
        }
    }
}
