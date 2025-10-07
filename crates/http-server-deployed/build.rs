use std::env;
use std::path::PathBuf;

fn main() {
    let proto_root = env::var("SIPHON_PROTO_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("../../../siphon"));

    let mut proto_dir = proto_root.clone();
    proto_dir.push("pb");

    println!("cargo:rerun-if-env-changed=SIPHON_PROTO_ROOT");
    println!(
        "cargo:rerun-if-changed={}",
        proto_dir.join("siphon/v1/repl_events.proto").display()
    );

    if let Ok(protoc) = protoc_bin_vendored::protoc_bin_path() {
        println!("cargo:warning=Using vendored protoc at {:?}", protoc);
        env::set_var("PROTOC", protoc);
    }

    prost_build::compile_protos(
        &[proto_dir.join("siphon/v1/repl_events.proto")],
        &[proto_dir],
    )
    .expect("Failed to compile siphon protos");
}
