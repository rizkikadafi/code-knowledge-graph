fn main() {
    // GITALY_PROTO_ROOT should point to the gitaly repo root (it will append /proto)
    let root =
        std::env::var("GITALY_PROTO_ROOT").unwrap_or_else(|_| "../../../gdk/gitaly".to_string());
    let proto_dir = format!("{root}/proto");

    println!("cargo:rerun-if-env-changed=GITALY_PROTO_ROOT");
    println!("cargo:rerun-if-changed={}", proto_dir);

    let protos = [
        format!("{proto_dir}/repository.proto"),
        format!("{proto_dir}/commit.proto"),
        format!("{proto_dir}/ref.proto"),
        format!("{proto_dir}/diff.proto"),
        format!("{proto_dir}/blob.proto"),
    ];

    if let Ok(protoc) = protoc_bin_vendored::protoc_bin_path() {
        println!("cargo:warning=Using vendored protoc at {:?}", protoc);
        // SAFETY: build script context.
        unsafe {
            std::env::set_var("PROTOC", protoc);
        }
    }

    tonic_prost_build::configure()
        .compile_protos(&protos, &[proto_dir])
        .expect("Failed to compile Gitaly protos");
}
