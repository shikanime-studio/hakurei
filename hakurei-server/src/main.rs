#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ponytail: tonic transport deferred until sim Command/Event types (#2)
    // exist to define the proto. Stub confirms the tokio runtime boots.
    println!("hakurei-server: runtime ready");
    Ok(())
}
