// build.rs
fn main() {
    #[cfg(windows)]
    {
        // Garante que o toolkit com rc.exe esteja no PATH durante a compilação
        let kit_path = r"C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64";
        if let Ok(current_path) = std::env::var("PATH") {
            if !current_path.contains(kit_path) {
                std::env::set_var("PATH", format!("{kit_path};{current_path}"));
            }
        }

        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Rust Print Server");
        res.set("FileDescription", "Rust Print Server - Servidor de Impressão e Ponto de Acesso Wi-Fi");
        res.set("LegalCopyright", "Rust Print Server");
        res.compile().expect("Falha ao compilar arquivo de recursos do Windows (.res) com rc.exe");
    }
}
