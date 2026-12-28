//! Gives the program its icon, its manifest and what Explorer says about it, and the decks of cards.
fn main() {
    println!("cargo:rerun-if-changed=res");
    // Reports of crashes tell which source they belong to. Without git they do not.
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    let git = std::process::Command::new("git").args(["rev-parse", "--short", "HEAD"]).output().ok().filter(|o| o.status.success());
    println!("cargo:rustc-env=SMOOTH_COMMIT={}", git.map_or("unknown".into(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string()));
    cards("tarot");
    cards("saints");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/smooth.ico").set_manifest_file("res/smooth.manifest").set("ProductName", "Smooth").set("FileDescription", "Smooth").set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
/// Every picture in one of the folders with cards, by its name.
fn cards(deck: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets").join(deck);
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut all: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "jpg")).collect();
    all.sort();
    let one = |p: &std::path::PathBuf| format!("({:?}, include_bytes!({:?})),", p.file_name().unwrap().to_str().unwrap(), p.to_str().unwrap());
    let text = format!("&[{}]", all.iter().map(one).collect::<String>());
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join(format!("{deck}.rs")), text).unwrap();
}
