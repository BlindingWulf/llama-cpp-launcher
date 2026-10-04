fn main() {
    println!("cargo:rerun-if-changed=../assets/launcher.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../assets/launcher.ico")
            .set("ProductName", "llama.cpp Launcher Rust")
            .set("FileDescription", "Native GGUF launcher")
            .set_manifest_file("app.manifest")
            .compile()
            .expect("Windows executable resources");
    }
}
