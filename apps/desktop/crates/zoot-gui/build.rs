fn main() {
    println!("cargo:rerun-if-changed=../../packaging/windows/zoot.ico");

    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/windows/zoot.ico");
        res.set("ProductName", "ZOOT — Zeroth Order Oil Tank");
        res.set(
            "FileDescription",
            "Local-first Arknights roster, collection, and material planner",
        );
        if let Err(err) = res.compile() {
            println!("cargo:warning=Could not embed Windows icon resource: {err}");
        }
    }
}
