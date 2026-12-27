fn main() -> Result<(), Box<dyn std::error::Error>> {
    // include root "proto" so buf PACKAGE_DIRECTORY_MATCH holds:
    // package `world` lives at proto/world/world.proto (dir "world").
    tonic_build::configure().compile_protos(&["proto/world/world.proto"], &["proto"])?;
    Ok(())
}
