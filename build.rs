fn main() {
    println!("cargo:rerun-if-changed=assets/icon/ufk.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon/ufk.ico")
        .set("FileDescription", "ufk")
        .set("ProductName", "ufk")
        .compile()
        .expect("the Windows resource compiler embeds the icon");
}
