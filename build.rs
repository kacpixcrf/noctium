use std::env;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn read_lock_version(package_name: &str) -> String {
    let target = format!("name = \"{package_name}\"");
    let lock = fs::read_to_string("Cargo.lock").unwrap_or_default();
    let mut in_package = false;
    for line in lock.lines().map(str::trim) {
        if line == "[[package]]" {
            in_package = false;
            continue;
        }
        if line == target {
            in_package = true;
            continue;
        }
        if in_package
            && let Some(version) = line.strip_prefix("version = ")
        {
            return version.trim_matches('"').to_string();
        }
    }
    "unknown".to_string()
}

fn write_embedded_locales() {
    let locales_dir = Path::new("assets/locales");
    let mut entries: Vec<(String, String)> = fs::read_dir(locales_dir)
        .unwrap_or_else(|error| panic!("failed to read assets/locales: {error}"))
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                return None;
            }
            let tag = path.file_stem()?.to_str()?.to_string();
            let canonical = fs::canonicalize(&path).ok()?;
            let raw = canonical.to_string_lossy();
            let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
            Some((tag, stripped.replace('\\', "/")))
        })
        .collect();
    entries.sort_by(|left, right| left.0.cmp(&right.0));

    let mut generated = String::from("const EMBEDDED_LOCALES: &[(&str, &str)] = &[\n");
    for (tag, path) in entries {
        generated.push_str(&format!("    (\"{tag}\", include_str!(\"{path}\")),\n"));
    }
    generated.push_str("];\n");

    let out_dir = env::var("OUT_DIR").unwrap_or_else(|error| panic!("missing OUT_DIR: {error}"));
    let output_path = Path::new(&out_dir).join("locales.rs");
    if let Err(error) = fs::write(output_path, generated) {
        panic!("failed to write locales.rs: {error}");
    }
    println!("cargo:rerun-if-changed=assets/locales");
}

#[cfg(windows)]
fn compile_windows_resources() {
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/icons/icon.ico")
        .set("ProductName", "Noctium Client")
        .set("FileDescription", "Noctium Client")
        .set("CompanyName", "kacpixcrf")
        .set("LegalCopyright", "Copyright (c) 2026 kacpixcrf");
    if let Err(error) = resource.compile() {
        panic!("failed to compile Windows resources: {error}");
    }
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
}

#[cfg(not(windows))]
fn compile_windows_resources() {}

fn main() {
    let build_timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    println!("cargo:rustc-env=BUILD_TIMESTAMP={build_timestamp}");
    println!("cargo:rustc-env=SLINT_VERSION={}", read_lock_version("slint"));
    println!("cargo:rustc-env=ONYXIUM_VERSION={}", read_lock_version("onyxium"));
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=Cargo.lock");
    write_embedded_locales();
    compile_windows_resources();

    if let Err(error) = slint_build::compile("ui/app.slint") {
        panic!("failed to compile Slint UI: {error}");
    }
}
