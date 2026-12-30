fn main() {
    println!("cargo:rerun-if-changed=assets/app/bytune.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut recursos = winresource::WindowsResource::new();
        // A janela procura o ícone de número 1.
        recursos.set_icon_with_id("assets/app/bytune.ico", "1");
        recursos.set("ProductName", "ByTune").set("FileDescription", "ByTune");
        recursos.compile().expect("não embuti o ícone");
    }
}
