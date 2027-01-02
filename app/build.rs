fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    const TITLE: &str = "法环工具箱";
    println!("cargo:rustc-env=APP_TITLE={TITLE}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let root = std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir");
        let icon = std::path::Path::new(&root).join("assets/app.ico");
        winresource::WindowsResource::new()
            .set_icon(&icon.to_string_lossy())
            .set("ProductName", TITLE)
            .set("FileDescription", TITLE)
            .compile()
            .expect("embed application icon");
    }
}
