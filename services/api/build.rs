fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto_root = "../../contracts/proto";
    let protos = [
        "ai/v1/pronunciation.proto",
        "ai/v1/speech.proto",
        "ai/v1/conversation.proto",
    ]
    .map(|p| format!("{proto_root}/{p}"));

    tonic_prost_build::configure()
        // Server stubs are only used by tests (in-process fake AI service).
        .build_server(true)
        .compile_protos(&protos, &[proto_root.to_string()])?;

    println!("cargo:rerun-if-changed={proto_root}");
    // sqlx::migrate! embeds migrations at compile time; rebuild when one is added.
    println!("cargo:rerun-if-changed=migrations");
    Ok(())
}
