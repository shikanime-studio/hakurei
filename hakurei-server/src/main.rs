use hakurei_server::serve;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = "0.0.0.0:50051".parse()?;
    tonic::transport::Server::builder()
        .add_service(serve())
        .serve(addr)
        .await?;
    Ok(())
}
