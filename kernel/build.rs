use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let linker_script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/arch/aarch64/link.ld");
    println!("cargo:rustc-link-arg=-T{linker_script}");
    println!("cargo:rerun-if-changed={linker_script}");
    build_user_programs();
}

/// The programs of ADR 0039 are a crate of their own (`user/`), built for the same
/// bare-metal target and embedded in the kernel image. A nested `cargo` with its
/// own target directory, so it does not wait on this build's lock, and none of the
/// kernel's flags (its linker script) leak into it.
fn build_user_programs() {
    let user = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../user");
    let target_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("user");
    let status = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(&user)
        .args([
            "build",
            "--release",
            "--quiet",
            "--target",
            "aarch64-unknown-none-softfloat",
        ])
        .arg("--target-dir")
        .arg(&target_dir)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("CARGO_TARGET_DIR")
        .status()
        .expect("run cargo to build the user programs");
    assert!(status.success(), "the user programs did not build");
    println!("cargo:rerun-if-changed={}", user.join("src").display());
    println!(
        "cargo:rerun-if-changed={}",
        user.join("Cargo.toml").display()
    );
    println!("cargo:rerun-if-changed={}", user.join("link.ld").display());
    println!("cargo:rerun-if-changed={}", user.join("build.rs").display());
}
