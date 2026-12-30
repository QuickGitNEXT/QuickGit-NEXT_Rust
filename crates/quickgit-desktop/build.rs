fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "QuickGitNext");
        res.set("FileDescription", "QuickGitNext");
        res.set("CompanyName", "QuickGitNEXT");
        res.set("LegalCopyright", "MIT");
        if let Err(e) = res.compile() {
            // Don't fail non-Windows cross builds that pull this file in.
            eprintln!("cargo:warning=winres failed (icon may be missing): {e}");
        }
    }
}
