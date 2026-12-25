//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    // Reports of crashes tell which source they belong to. Without git they do not.
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    let git = std::process::Command::new("git").args(["rev-parse", "--short", "HEAD"]).output().ok().filter(|o| o.status.success());
    println!("cargo:rustc-env=SMOOTH_COMMIT={}", git.map_or("unknown".into(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string()));
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/smooth.ico").set_manifest_file("res/smooth.manifest").set("ProductName", "Smooth").set("FileDescription", "Smooth").set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
