use clap::Parser;
use hakurei_server::world::battle_service_client::BattleServiceClient;
use hakurei_server::world::lobby_service_client::LobbyServiceClient;
use hakurei_server::world::{Coord, GetStateRequest, MoveRequest, SelectCharacterRequest};

#[derive(Parser)]
#[command(about = "Smoke-test the battle gRPC server")]
struct Args {
    /// Server address to connect to.
    #[arg(long, default_value = "http://127.0.0.1:50051")]
    addr: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let mut client = BattleServiceClient::connect(args.addr.clone()).await?;
    let mut lobby = LobbyServiceClient::connect(args.addr).await?;

    // 0. SelectCharacter: start a private battle as Reimu.
    let battle_id = lobby
        .select_character(SelectCharacterRequest::default())
        .await?
        .into_inner()
        .battle_id;
    println!("select_character: battle_id={battle_id}");

    // 1. GetState — read-only liveness probe (ADR-0007).
    let resp = client
        .get_state(GetStateRequest { battle_id })
        .await?
        .into_inner();
    println!("get_state: tick={}", resp.tick);

    // 2. Move entity 0 — exercises the full sim seam over the wire.
    let resp = client
        .r#move(MoveRequest {
            battle_id,
            actor: 0,
            path: vec![Coord { x: 1, y: 0 }],
        })
        .await?
        .into_inner();
    println!("move accepted={}", resp.accepted);

    // 3. GetState again — tick should have advanced if the move was accepted.
    let resp = client
        .get_state(GetStateRequest { battle_id })
        .await?
        .into_inner();
    println!("get_state after move: tick={}", resp.tick);

    println!("smoke ok");
    Ok(())
}
