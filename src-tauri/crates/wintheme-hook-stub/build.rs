use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let def_path = manifest_dir.join("exports.def");
    println!("cargo:rerun-if-changed={}", def_path.display());

    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def_path.display());
    println!("cargo:rustc-cdylib-link-arg=/NODEFAULTLIB");
    println!("cargo:rustc-cdylib-link-arg=/BREPRO");
    if arch == "x86" {
        println!("cargo:rustc-cdylib-link-arg=/ENTRY:_DllMainCRTStartup@12");
    } else {
        println!("cargo:rustc-cdylib-link-arg=/ENTRY:_DllMainCRTStartup");
    }
}
