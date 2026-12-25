//! Puts the program into the installer, together with its sum. `SMOOTH_PAYLOAD` is the path of the finished `smooth.exe`.
//! Without it there is still something to compile and to test, but it refuses to install.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=SMOOTH_PAYLOAD");
    println!("cargo:rerun-if-changed=../shell/res");
    let program = match std::env::var_os("SMOOTH_PAYLOAD").map(PathBuf::from) {
        Some(p) => {
            println!("cargo:rerun-if-changed={}", p.display());
            std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        }
        None => vec![],
    };
    let sum = if program.is_empty() { String::new() } else { smooth_platform::util::sha256(&program) };
    std::fs::write(PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("smooth.exe"), program).unwrap();
    println!("cargo:rustc-env=SMOOTH_SUM={sum}");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../shell/res/smooth.ico").set_manifest_file("../shell/res/smooth.manifest");
    r.set("ProductName", "Smooth").set("FileDescription", "Smooth Setup").set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
