fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Prefer system protoc if available, otherwise fall back to protoc-prebuilt
    let has_system_protoc = std::env::var_os("PROTOC").is_some()
        || std::process::Command::new("protoc")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());

    if !has_system_protoc {
        let (protoc_bin, _) = protoc_prebuilt::init("21.12")
            .map_err(|e| format!("Failed to initialize protoc: {e}"))?;
        std::env::set_var("PROTOC", protoc_bin);
    }

    // Compile protobuf files into Rust code
    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .out_dir("src/grpc") // Output directory for generated code
        .compile_protos(
            &[
                "proto/kv.proto",
                "proto/management.proto",
                "proto/raft.proto",
            ],
            &["proto"], // Include directory
        )?;

    // Tell Cargo to re-run this build script if any proto file changes
    println!("cargo:rerun-if-changed=proto/kv.proto");
    println!("cargo:rerun-if-changed=proto/management.proto");
    println!("cargo:rerun-if-changed=proto/raft.proto");
    println!("cargo:rerun-if-changed=proto");

    Ok(())
}
