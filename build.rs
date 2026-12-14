fn main() {
    println!("cargo:rerun-if-changed=assets/relauncher.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/relauncher.ico")
        .set("ProductName", "ReLauncher")
        .set("FileDescription", "ReLauncher for Windows")
        .set("OriginalFilename", "ReLauncher.exe")
        .set("CompanyName", "ReLauncher")
        .compile()
        .expect("Windows resource compilation failed");
}
