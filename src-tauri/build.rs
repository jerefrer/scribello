fn main() {
    link_clang_runtime();
    weak_link_core_audio();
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

/// cpal's loopback capture imports `AudioHardwareCreateProcessTap`, which only
/// exists from macOS 14.2. Linking CoreAudio weakly turns that import into a
/// weak one so the app still launches on macOS 12 to 14.1; the call feature
/// checks the OS version before it touches the symbol.
fn weak_link_core_audio() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,CoreAudio");
    }
}
