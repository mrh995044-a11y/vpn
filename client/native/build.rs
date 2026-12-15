#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
    let mut resource = winres::WindowsResource::new();
    resource.set_manifest_file("app.manifest");
    resource.set_icon("../src-tauri/icons/icon.ico");
    resource.compile().expect("failed to embed Windows application manifest");
}
#[cfg(not(windows))]
fn main() {}
