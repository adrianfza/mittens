use std::path::PathBuf;
use std::{env, fs};

#[allow(dead_code)]
#[path = "src/resource.rs"]
mod resource;

const ICON: &str = "assets/icon/mittens.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/resource.rs");
    println!("cargo:rerun-if-changed={ICON}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let Some(arch) = resource::Arch::from_cargo(&arch) else {
        println!("cargo:warning=no program icon: the {arch} target is not supported by build.rs");
        return;
    };
    let ico = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join(ICON);
    let bytes = fs::read(&ico).unwrap_or_else(|e| panic!("cannot read {}: {e}", ico.display()));
    let images = resource::parse_ico(&bytes).unwrap_or_else(|e| panic!("{}: {e}", ico.display()));
    let extension = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        "obj"
    } else {
        "o"
    };
    let object = PathBuf::from(env::var("OUT_DIR").unwrap()).join(format!("icon.{extension}"));
    fs::write(&object, resource::coff_object(arch, &images)).unwrap();
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
