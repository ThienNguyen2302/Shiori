fn main() {
    println!("cargo:rerun-if-changed=images/shiori.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("images/shiori.ico");
        resource
            .compile()
            .expect("failed to compile Windows executable resources");
    }
}
