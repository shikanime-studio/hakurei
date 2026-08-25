use clap::Parser;
use hakurei_server::world::battle_service_client::BattleServiceClient;
use hakurei_server::world::{Coord, GetStateRequest, MoveRequest};

#[derive(Parser)]
#[command(about = "Smoke-test the battle gRPC server")]
struct Args {
    /// Server address to connect to.
    #[arg(long, default_value = "http://0.0.0.0:50051")]
    addr: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let mut client = BattleServiceClient::connect(args.addr).await?;

    // 1. GetState — read-only liveness probe (ADR-0007).
    let resp = client
        .get_state(GetStateRequest { battle_id: None })
        .await?
        .into_inner();
    println!("get_state: tick={}", resp.tick);

    // 2. Move entity 0 — exercises the full sim seam over the wire.
    let resp = client
        .r#move(MoveRequest {
            battle_id: None,
            actor: 0,
            path: vec![Coord { x: 1, y: 0 }],
        })
        .await?
        .into_inner();
    println!("move accepted={}", resp.accepted);

    // 3. GetState again — tick should have advanced if the move was accepted.
    let resp = client
        .get_state(GetStateRequest { battle_id: None })
        .await?
        .into_inner();
    println!("get_state after move: tick={}", resp.tick);

    println!("smoke ok");
    Ok(())
}
