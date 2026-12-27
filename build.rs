fn main() {
    slint_build::compile("ui/app.slint").expect("the UI must compile");

    println!("cargo:rerun-if-changed=assets/lente.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/lente.ico")
            .compile()
            .expect("the Windows resources must compile");
    }
}
