use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=proto");
    println!("cargo::rerun-if-changed=filter");
    let files = protox::compile(["monitor.proto", "blocks.proto", "saved.proto", "init.proto"], ["proto"])?;
    tonic_prost_build::configure().compile_fds(files)?;

    // The filter is loaded into virtax's monitor and carried inside ferry's own program (src/ready.rs).
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let filter = out.join("filter.so");
    let built = Command::new("gcc")
        .args(["-O2", "-Wall", "-Wextra", "-Werror", "-fPIC", "-shared", "-nostdlib", "-ffreestanding"])
        .args(["-fno-stack-protector", "-Wl,-soname,ferry-filter.so", "-Wl,-z,noexecstack"])
        .args(["filter/filter.c", "-o"])
        .arg(&filter)
        .status()?;
    if !built.success() {
        return Err("the filter does not compile".into());
    }
    // And once more as a part of ferry, which asks it what a machine would be shown.
    let (asks, all) = (out.join("asks.o"), out.join("libasks.a"));
    let built = Command::new("gcc")
        .args(["-O2", "-Wall", "-Wextra", "-Werror", "-fPIC", "-ffreestanding", "-fno-stack-protector", "-DFERRY_ASKS", "-c", "filter/filter.c", "-o"])
        .arg(&asks)
        .status()?;
    let _ = std::fs::remove_file(&all);
    if !built.success() || !Command::new("ar").arg("crs").arg(&all).arg(&asks).status()?.success() {
        return Err("the filter does not compile as a part of ferry".into());
    }
    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static=asks");
    Ok(())
}
