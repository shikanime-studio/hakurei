fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Compile the vendored world.proto (a standalone copy — hakurei-agent must
    // not depend on the hakurei-server / hakurei-core crates; it is a client
    // that infuses life into the world, like a real player / A2A peer).
    tonic_build::configure()
        .build_server(false)
        .compile_protos(&["proto/world.proto"], &["proto"])?;
    Ok(())
}
