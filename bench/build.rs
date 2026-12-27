//! ONNX Runtime's CoreML code calls `__isPlatformVersionAtLeast`, which lives in clang's
//! compiler-rt; rustc links with `-nodefaultlibs`, so link it explicitly on macOS.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = Command::new("clang").arg("--print-resource-dir").output();
    let Ok(out) = out else {
        println!("cargo:warning=clang not found; install the Xcode command line tools");
        return;
    };
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    println!("cargo:rustc-link-search=native={dir}/lib/darwin");
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
