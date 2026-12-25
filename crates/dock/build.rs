use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=proto");
    println!("cargo::rerun-if-changed=filter");
    let files = protox::compile(["monitor.proto", "blocks.proto", "saved.proto", "init.proto"], ["proto"])?;
    tonic_prost_build::configure().compile_fds(files)?;

    // The filter is loaded into virtax's monitor and carried inside ferry's own program (src/ready.rs).
    let filter = PathBuf::from(std::env::var("OUT_DIR")?).join("filter.so");
    let built = Command::new("gcc")
        .args(["-O2", "-Wall", "-Wextra", "-Werror", "-fPIC", "-shared", "-nostdlib", "-ffreestanding"])
        .args(["-fno-stack-protector", "-Wl,-soname,ferry-filter.so", "-Wl,-z,noexecstack"])
        .args(["filter/filter.c", "-o"])
        .arg(&filter)
        .status()?;
    if !built.success() {
        return Err("the filter does not compile".into());
    }
    Ok(())
}
