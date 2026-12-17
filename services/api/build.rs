fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto_root = "../../contracts/proto";
    let protos = [
        "ai/v1/pronunciation.proto",
        "ai/v1/speech.proto",
        "ai/v1/conversation.proto",
    ]
    .map(|p| format!("{proto_root}/{p}"));

    tonic_prost_build::configure()
        .build_server(false)
        .compile_protos(&protos, &[proto_root.to_string()])?;

    println!("cargo:rerun-if-changed={proto_root}");
    // sqlx::migrate! embeds migrations at compile time; rebuild when one is added.
    println!("cargo:rerun-if-changed=migrations");
    Ok(())
}
