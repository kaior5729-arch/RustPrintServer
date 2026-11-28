// build.rs
fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        println!("cargo:rerun-if-changed=build.rs");

        let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let rc_path = out_dir.join("app.rc");
        let res_path = out_dir.join("app.o");

        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let icon_file = std::path::Path::new(&manifest_dir).join("assets").join("icon.ico");
        let icon_escaped = icon_file.to_str().unwrap().replace('\\', "/");

        let rc_content = format!(
            "1 ICON \"{}\"\r\n\
             1 VERSIONINFO\r\n\
             FILEVERSION 0,1,0,0\r\n\
             PRODUCTVERSION 0,1,0,0\r\n\
             FILEOS 0x40004\r\n\
             FILETYPE 0x1\r\n\
             {{\r\n\
               BLOCK \"StringFileInfo\" {{\r\n\
                 BLOCK \"040904b0\" {{\r\n\
                   VALUE \"FileDescription\", \"Rust Print Server - Servidor de Impressão e Ponto de Acesso Wi-Fi\"\r\n\
                   VALUE \"ProductName\", \"Rust Print Server\"\r\n\
                   VALUE \"ProductVersion\", \"0.1.0\"\r\n\
                   VALUE \"FileVersion\", \"0.1.0\"\r\n\
                   VALUE \"LegalCopyright\", \"Rust Print Server\"\r\n\
                 }}\r\n\
               }}\r\n\
               BLOCK \"VarFileInfo\" {{\r\n\
                 VALUE \"Translation\", 0x0409, 1200\r\n\
               }}\r\n\
             }}\r\n",
            icon_escaped
        );
        std::fs::write(&rc_path, rc_content).unwrap();

        // Tenta compilar com windres (ambiente MinGW/GNU)
        let windres_status = std::process::Command::new("windres")
            .arg("-i")
            .arg(&rc_path)
            .arg("-o")
            .arg(&res_path)
            .arg("-O")
            .arg("coff")
            .status();

        if let Ok(s) = windres_status {
            if s.success() {
                // Passa o arquivo .o diretamente para o linker GNU ld
                println!("cargo:rustc-link-arg={}", res_path.display());
                return;
            }
        }

        // Fallback: winres padrão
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
        let _ = res.compile();
    }
}
