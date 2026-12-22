fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/Snapink.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/Snapink.ico")
        .set("ProductName", "Snapink")
        .set("FileDescription", "Snapink")
        .set("OriginalFilename", "Snapink.exe")
        .compile()
        .expect("Could not embed the Snapink icon and version information");
}
