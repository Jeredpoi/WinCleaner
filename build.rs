fn main() {
    #[cfg(windows)]
    {
        if std::path::Path::new("assets/icon.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "WinCleaner");
            res.set("FileDescription", "WinCleaner — Windows junk cleaner");
            res.set("LegalCopyright", "Copyright (c) 2026 Jeredpoi");
            res.compile().expect("failed to compile Windows resources");
        }
    }
}
