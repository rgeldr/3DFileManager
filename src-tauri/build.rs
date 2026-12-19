fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows-msvc") {
        // Bins and the lib unit-test exe both need one Common Controls v6 manifest.
        // tauri-build's resource manifest is bins-only, and a second linker manifest
        // makes the debug app link fail with a duplicate MANIFEST resource.
        if let Err(error) = tauri_build::try_build(
            tauri_build::Attributes::new().windows_attributes(
                tauri_build::WindowsAttributes::new_without_app_manifest(),
            ),
        ) {
            println!("{error:#}");
            std::process::exit(1);
        }
        link_msvc_manifest();
    } else {
        tauri_build::build();
        link_gnu_test_manifest();
    }
}

// Rust's default test-harness manifest does not request Common Controls v6.
// The library links TaskDialogIndirect, so without this the test exe dies
// during process startup on Windows.
fn link_gnu_test_manifest() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows-gnu") {
        return;
    }
    // Release app binary already gets a manifest from tauri-winres; linking ours too
    // triggers GNU ld ".rsrc merge failure: multiple non-default manifests".
    if std::env::var("CARGO_CFG_DEBUG_ASSERTIONS").is_err() {
        return;
    }
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let rc = std::path::Path::new(&manifest_dir).join("windows/controls.manifest.rc");
    let obj = std::path::Path::new(&out_dir).join("controls-manifest.o");
    let status = std::process::Command::new("windres")
        .current_dir(rc.parent().unwrap())
        .arg("-i")
        .arg(&rc)
        .arg("-o")
        .arg(&obj)
        .status();
    match status {
        Ok(code) if code.success() => {
            println!("cargo:rustc-link-arg={}", obj.display());
            println!("cargo:rerun-if-changed={}", rc.display());
        }
        other => {
            println!("cargo:warning=could not compile the Windows test manifest: {other:?}");
        }
    }
}

// rustc-link-arg reaches lib unit tests. rustc-link-arg-tests does not: cargo
// rejects it unless the package has an integration test target.
fn link_msvc_manifest() {
    let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("windows/controls.manifest.xml");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!("cargo:rerun-if-changed={}", manifest.display());
}
