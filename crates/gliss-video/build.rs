//! Compiles `native/static_skip.cpp` against the headers of the OpenH264
//! sources that `openh264-sys2` builds, which that crate does not export.

use std::{env, path::PathBuf, process::Command};

fn cargo_metadata(offline: bool) -> Result<Vec<u8>, String> {
    let mut command = Command::new(env::var_os("CARGO").unwrap());
    command
        .args(["metadata", "--format-version=1", "--locked"])
        .arg(format!("--filter-platform={}", env::var("TARGET").unwrap()))
        .current_dir(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    if offline {
        command.arg("--offline");
    }
    let output = command.output().expect("run cargo metadata");
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn openh264_sources() -> PathBuf {
    // It wants every package of the workspace. A clean machine that builds this
    // crate alone has not downloaded the others yet.
    let output = cargo_metadata(true)
        .or_else(|_| cargo_metadata(false))
        .unwrap_or_else(|error| panic!("cargo metadata failed: {error}"));
    let metadata: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let manifest = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|package| package["name"] == "openh264-sys2")
        .and_then(|package| package["manifest_path"].as_str())
        .expect("openh264-sys2 is a dependency");
    PathBuf::from(manifest).with_file_name("upstream")
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // It pins the version of `openh264-sys2`.
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=native/static_skip.cpp");
    let codec = openh264_sources().join("codec");
    let mut build = cc::Build::new();
    for directory in [
        "api/wels",
        "common/inc",
        "encoder/core/inc",
        "encoder/plus/inc",
        "processing/interface",
    ] {
        build.include(codec.join(directory));
    }
    build
        .cpp(true)
        .std("c++11")
        .warnings(false)
        .flag_if_supported("-fno-strict-aliasing")
        .file("native/static_skip.cpp")
        .compile("gliss_static_skip");
}
