fn main() {
    slint_build::compile("ui/app.slint").expect("compile ui/app.slint");
    println!("cargo:rerun-if-changed=ui/ikon.ico");
    winresource::WindowsResource::new().set_icon("ui/ikon.ico").set("ProductName", "TFT Rank Tracker Overlay").set("FileDescription", "TFT Rank Tracker Overlay")
        .compile().expect("ikon exe");
}
