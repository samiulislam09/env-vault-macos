fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "macos" {
        let _ = std::fs::create_dir_all("bin");
        let _ = std::process::Command::new("clang")
            .args([
                "-O2",
                "-arch", "x86_64",
                "-arch", "arm64",
                "-framework", "LocalAuthentication",
                "-framework", "Foundation",
                "-o", "bin/localvault-touchid",
                "touchid.m",
            ])
            .status();
    }
    tauri_build::build()
}
