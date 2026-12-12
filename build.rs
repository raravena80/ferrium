use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto/kv.proto");
    println!("cargo:rerun-if-changed=proto/management.proto");
    println!("cargo:rerun-if-changed=proto/raft.proto");

    // If the generated protobuf files already exist in src/grpc/ and regeneration
    // isn't explicitly requested, skip invoking protoc or downloading protoc-prebuilt.
    let pregenerated = [
        "src/grpc/ferrium.kv.rs",
        "src/grpc/ferrium.management.rs",
        "src/grpc/ferrium.raft.rs",
    ];
    let force_regen = std::env::var_os("FERRIUM_REGEN_PROTO").is_some();
    if !force_regen && pregenerated.iter().all(|p| Path::new(p).exists()) {
        return Ok(());
    }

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
        .out_dir("src/grpc")
        .compile_protos(
            &[
                "proto/kv.proto",
                "proto/management.proto",
                "proto/raft.proto",
            ],
            &["proto"],
        )?;

    Ok(())
}
