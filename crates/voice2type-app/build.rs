use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../../assets/logo/voice2type.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let output = out_dir.join("voice2type-resource.o");
    let mut last_error = String::new();
    for tool in ["windres", "x86_64-w64-mingw32-windres"] {
        let status = Command::new(tool)
            .args([
                "-I",
                "../../assets/logo",
                "-i",
                "app.rc",
                "-o",
                output.to_str().expect("output path is UTF-8"),
                "-O",
                "coff",
            ])
            .status();
        match status {
            Ok(status) if status.success() => {
                println!("cargo:rustc-link-arg-bin=voice2type={}", output.display());
                return;
            }
            Ok(status) => last_error = format!("{tool} exited with {status}"),
            Err(error) => last_error = format!("{tool}: {error}"),
        }
    }
    panic!("failed to compile the Windows resource file: {last_error}");
}
