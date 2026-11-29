fn main() {
    link_clang_runtime();
    tauri_build::build()
}

/// whisper.cpp's Metal code checks the macOS version at run time (`@available`).
/// When the app targets an older macOS than the SDK (12.0 for the release
/// build), that check calls `__isPlatformVersionAtLeast` from the compiler's
/// runtime library, which rustc leaves out since it links with
/// `-nodefaultlibs`. The macos-15 CI image fails to link without it.
fn link_clang_runtime() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let dir = std::process::Command::new("xcrun")
        .args(["clang", "--print-runtime-dir"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    match dir {
        Some(dir) if !dir.is_empty() => {
            println!("cargo:rustc-link-search=native={dir}");
            println!("cargo:rustc-link-lib=static=clang_rt.osx");
        }
        _ => println!("cargo:warning=clang runtime not found; linking may fail for older macOS targets"),
    }
}
