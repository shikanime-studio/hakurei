use clap::Parser;
use hakurei_server::world::command::Kind;
use hakurei_server::world::world_service_client::WorldServiceClient;
use hakurei_server::world::{ApplyRequest, Command, Coord, EndTurn, KeepaliveRequest, Move};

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

    // 1. Keepalive — read-only liveness.
    let resp = client.keepalive(KeepaliveRequest {}).await?.into_inner();
    println!("keepalive: tick={}", resp.tick);

    // 2. Apply a Move command — exercises the full sim seam over the wire.
    let move_cmd = Command {
        kind: Some(Kind::Move(Move {
            actor: 0,
            path: vec![Coord { x: 1, y: 0 }],
        })),
    };
    let resp = client
        .apply(ApplyRequest {
            command: Some(move_cmd),
        })
        .await?
        .into_inner();
    println!("apply move: {} events", resp.events.len());

    // 3. EndTurn — advance the turn.
    let end_turn = Command {
        kind: Some(Kind::EndTurn(EndTurn {})),
    };
    let resp = client
        .apply(ApplyRequest {
            command: Some(end_turn),
        })
        .await?
        .into_inner();
    println!("apply end_turn: {} events", resp.events.len());

    // 4. Keepalive again — tick should have advanced.
    let resp = client.keepalive(KeepaliveRequest {}).await?.into_inner();
    println!("keepalive after commands: tick={}", resp.tick);

    println!("smoke ok");
    Ok(())
}
