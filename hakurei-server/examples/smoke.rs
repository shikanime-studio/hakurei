use clap::Parser;
use hakurei_server::world::world_service_client::WorldServiceClient;
use hakurei_server::world::{Command, Noop, StepRequest, World, command::Kind};

#[derive(Parser)]
#[command(about = "Smoke-test the world gRPC server")]
struct Args {
    /// Server address to connect to.
    #[arg(long, default_value = "http://0.0.0.0:50051")]
    addr: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let mut client = WorldServiceClient::connect(args.addr).await?;
    let req = StepRequest {
        state: Some(World { tick: 41 }),
        command: Some(Command {
            kind: Some(Kind::Noop(Noop {})),
        }),
    };
    let resp = client.step(req).await?.into_inner();
    let tick = resp.state.as_ref().unwrap().tick;
    assert_eq!(tick, 42, "Noop must advance tick by one");
    assert_eq!(resp.events.len(), 1, "exactly one event expected");
    println!("smoke ok: tick={tick} events={}", resp.events.len());
    Ok(())
}
