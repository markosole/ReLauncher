fn main() {
    println!("cargo:rerun-if-changed=assets/relauncher.ico");
    // MSVC otherwise retains a CodeView pointer even for a stripped Cargo profile.
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rustc-link-arg-bin=ReLauncher=/DEBUG:NONE");
    }
    winresource::WindowsResource::new()
        .set_icon("assets/relauncher.ico")
        .set("ProductName", "ReLauncher")
        .set("FileDescription", "ReLauncher for Windows")
        .set("OriginalFilename", "ReLauncher.exe")
        .set("CompanyName", "ReLauncher")
        .compile()
        .expect("Windows resource compilation failed");
}
