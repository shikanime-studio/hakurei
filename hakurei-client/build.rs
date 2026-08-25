fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Single vendored copy of the world.proto. hakurei-client is the one true
    // home for the generated BattleService client (issue #96/#98): both
    // hakurei-app (desktop) and hakurei-agent (brains) consume it instead of
    // each vendoring their own proto + regenerating a divergent client.
    tonic_build::configure()
        .build_server(false)
        .compile_protos(&["proto/world.proto"], &["proto"])?;
    Ok(())
}
