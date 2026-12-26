use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=bpf");
    let programs = PathBuf::from(std::env::var("OUT_DIR")?).join("way.bpf.o");
    let headers = format!("-I/usr/include/{}-linux-gnu", std::env::var("CARGO_CFG_TARGET_ARCH")?);
    let built = Command::new("clang")
        .args(["-O2", "-g", "-Wall", "-Werror", "-target", "bpf", &headers, "-c", "bpf/way.bpf.c", "-o"])
        .arg(&programs)
        .status()?;
    if !built.success() {
        return Err("the packet programs do not compile".into());
    }
    Ok(())
}
