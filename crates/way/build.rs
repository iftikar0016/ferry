use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=bpf");
    let headers = format!("-I/usr/include/{}-linux-gnu", std::env::var("CARGO_CFG_TARGET_ARCH")?);
    for name in ["way", "front"] {
        let built = Command::new("clang")
            .args(["-O2", "-g", "-Wall", "-Werror", "-target", "bpf", &headers, "-c", &format!("bpf/{name}.bpf.c"), "-o"])
            .arg(PathBuf::from(std::env::var("OUT_DIR")?).join(format!("{name}.bpf.o")))
            .status()?;
        if !built.success() {
            return Err(format!("the packet programs of {name} do not compile").into());
        }
    }
    Ok(())
}
