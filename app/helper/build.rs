//! Writes the SHA-256 of every file in app/sound into the helper, so that with administrator rights it only ever uses the files it
//! was built with, and gives the exe its name, version and icon.

use sha2::{Digest, Sha256};
use std::{env, fs, path::Path};

fn main() {
    static_vcruntime::metabuild();      // a clean PC may not have the Visual C++ runtime
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../sound");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    names.sort();
    let rows: String = names.iter().map(|p| {
        println!("cargo:rerun-if-changed={}", p.display());
        let hash: String = Sha256::digest(fs::read(p).unwrap()).iter().map(|b| format!("{b:02x}")).collect();
        format!("({:?}, {hash:?}),\n", p.file_name().unwrap().to_str().unwrap())
    }).collect();
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("files.rs"), format!("pub const FILES: &[(&str, &str)] = &[\n{rows}];\n")).unwrap();
    if env::var("CARGO_CFG_WINDOWS").is_ok() {
        let v = env::var("CARGO_PKG_VERSION").unwrap();
        let comma = v.split('-').next().unwrap().replace('.', ",") + ",0";
        let rc = format!(r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Quân (QuanNH26)"
      VALUE "FileDescription", "Vellotone device helper"
      VALUE "ProductName", "Vellotone"
      VALUE "OriginalFilename", "vellotone-helper.exe"
      VALUE "FileVersion", "{v}"
      VALUE "ProductVersion", "{v}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#, icon = "../src-tauri/icons/icon.ico", manifest = "helper.manifest");
        let here = env::var("CARGO_MANIFEST_DIR").unwrap();
        let rc = rc.replace("../src-tauri", &format!("{}/../src-tauri", here.replace('\\', "/"))).replace("\"helper.manifest\"", &format!("\"{}/helper.manifest\"", here.replace('\\', "/")));
        let f = Path::new(&env::var("OUT_DIR").unwrap()).join("helper.rc");
        fs::write(&f, rc).unwrap();
        println!("cargo:rerun-if-changed=helper.manifest");
        embed_resource::compile(&f, embed_resource::NONE).manifest_required().unwrap();
    }
}
