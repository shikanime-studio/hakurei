//! Adversarial playtest harness (multi-agent validation round).
//!
//! Each check prints a machine-parsable line: `FIND <n> PASS|BUG: <evidence>`.
//! A final `VERDICT` line summarizes. The test PASSES as long as the server
//! stays reachable — bugs are reported, not asserted.

use std::time::Duration;

use hakurei_server::world::battle_service_client::BattleServiceClient;
use hakurei_server::world::{
    CastRequest, Coord, EndTurnRequest, EntityState, GetStateRequest, MoveRequest,
    SubscribeRequest, World,
};
use tokio_stream::StreamExt;

fn find<'a>(w: &'a World, id: u32) -> &'a EntityState {
    w.entities.iter().find(|e| e.id == id).unwrap()
}

fn pxy(e: &EntityState) -> (i32, i32) {
    e.pos.as_ref().map(|c| (c.x, c.y)).unwrap_or((0, 0))
}

fn dump(tag: &str, w: &World) {
    println!(
        "[{}] tick={} active={} winner={:?}",
        tag, w.tick, w.active_entity, w.winner
    );
    for e in &w.entities {
        let (x, y) = pxy(e);
        println!(
            "  ent{} class={} faction={} pos=({},{}) hp={}/{} ap={} mp={} alive={}",
            e.id, e.class, e.faction, x, y, e.hp, e.max_hp, e.ap, e.mp, e.alive
        );
    }
}

/// Chebyshev-orthogonal step path toward a target, capped at max steps.
fn walk_path(from: (i32, i32), to: (i32, i32), max_steps: usize) -> Vec<Coord> {
    let mut path = Vec::new();
    let (mut x, mut y) = from;
    for _ in 0..max_steps {
        if x == to.0 && y == to.1 {
            break;
        } else if y != to.1 {
            y += (to.1 - y).signum();
        } else {
            x += (to.0 - x).signum();
        }
        path.push(Coord { x, y });
    }
    path
}

#[tokio::test]
async fn playtest_report() {
    let addr =
        std::env::var("HAKUREI_TEST_ADDR").unwrap_or_else(|_| "http://127.0.0.1:50150".into());
    let scenario = std::env::var("HAKUREI_SCENARIO").unwrap_or_else(|_| "skirmish".into());
    let client = match BattleServiceClient::connect(addr.clone()).await {
        Ok(c) => c,
        Err(_) => {
            eprintln!("playtest: no server at {addr} (set HAKUREI_TEST_ADDR); skipping");
            return;
        }
    };
    let mut client = client;

    // ---- CHECK 1: boot snapshot integrity ----
    let mut stream = client
        .subscribe(SubscribeRequest { battle_id: None })
        .await
        .expect("subscribe")
        .into_inner();
    let w0 = tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("snapshot timeout")
        .expect("stream ended")
        .expect("grpc");
    dump("BOOT", &w0);
    let expected_ents = if scenario == "scarlet_devil_mansion" {
        3
    } else {
        w0.entities.len()
    };
    let ok1 = w0.entities.len() == expected_ents
        && w0.entities.iter().all(|e| e.hp > 0 && e.max_hp >= e.hp)
        && !w0.entities.is_empty();
    println!(
        "FIND 1 {}: boot snapshot integrity ({} entities)",
        if ok1 { "PASS" } else { "BUG" },
        w0.entities.len()
    );

    // ---- CHECK 2: out-of-turn command rejected ----
    let active0 = w0.active_entity;
    let other = w0.entities.iter().find(|e| e.id != active0).unwrap().id;
    let r = client
        .r#move(MoveRequest {
            battle_id: None,
            actor: other,
            path: vec![Coord {
                x: pxy(find(&w0, other)).0 + 1,
                y: pxy(find(&w0, other)).1,
            }],
        })
        .await
        .expect("move rpc")
        .into_inner();
    println!(
        "FIND 2 {} : out-of-turn move actor{} accepted={}",
        if r.accepted { "BUG" } else { "PASS" },
        other,
        r.accepted
    );

    // ---- CHECK 3: winner never set at boot ----
    println!(
        "FIND 3 {} : winner at boot = {:?}",
        if w0.winner.is_some() { "BUG" } else { "PASS" },
        w0.winner
    );

    // ---- CHECK 4: play loop — drive to battle end or budget ----
    let budget_start = std::time::Instant::now();
    let mut casts = 0u32;
    let mut ai_moves = 0u32;
    let mut stalls = 0u32;
    let mut last_tick = w0.tick;
    let mut stuck_since: Option<std::time::Instant> = None;
    let mut outcome = String::from("budget-exhausted");
    let mut hp_seen: std::collections::HashMap<u32, u32> =
        w0.entities.iter().map(|e| (e.id, e.hp)).collect();

    loop {
        if budget_start.elapsed() > Duration::from_secs(150) {
            break;
        }
        let st = client
            .get_state(GetStateRequest { battle_id: None })
            .await
            .expect("state")
            .into_inner();
        if let Some(w) = st.winner {
            outcome = format!("battle-ended winner=faction{}", w);
            break;
        }
        let Some(actor) = st.entities.iter().find(|e| e.id == st.active_entity) else {
            break;
        };

        // Stall detection: same tick for >20s means nobody can act.
        if st.tick == last_tick {
            if stuck_since
                .map(|t| t.elapsed() > Duration::from_secs(20))
                .unwrap_or(false)
            {
                stalls += 1;
                println!(
                    "FIND STALL BUG: tick frozen at {} with active entity {}",
                    st.tick, st.active_entity
                );
                outcome = "soft-lock".into();
                break;
            }
            if stuck_since.is_none() {
                stuck_since = Some(std::time::Instant::now());
            }
        } else {
            last_tick = st.tick;
            stuck_since = None;
        }

        if !actor.alive {
            let _ = client.end_turn(EndTurnRequest { battle_id: None }).await;
            tokio::time::sleep(Duration::from_millis(400)).await;
            continue;
        }
        if actor.faction == 2 {
            // AI turn: observe, wait briefly; AI driver should act.
            tokio::time::sleep(Duration::from_millis(1200)).await;
            while let Ok(Some(Ok(w))) =
                tokio::time::timeout(Duration::from_millis(200), stream.next()).await
            {
                let _ = w;
            }
            let st2 = client
                .get_state(GetStateRequest { battle_id: None })
                .await
                .expect("state")
                .into_inner();
            if st2.tick > st.tick || st2.active_entity != st.active_entity {
                ai_moves += 1;
                for e in &st2.entities {
                    if let Some(prev) = hp_seen.get(&e.id) {
                        if *prev > e.hp {
                            println!("AI-DAMAGE ent{} hp {}->{}", e.id, prev, e.hp);
                        }
                    }
                }
                for e in &st2.entities {
                    hp_seen.insert(e.id, e.hp);
                }
            }
            continue;
        }

        // Player turn: approach nearest enemy then cast.
        let enemies: Vec<&EntityState> = st
            .entities
            .iter()
            .filter(|e| e.faction == 2 && e.alive)
            .collect();
        let Some(target) = enemies.iter().min_by_key(|e| {
            let (ex, ey) = pxy(e);
            let (ax, ay) = pxy(actor);
            (ex - ax).abs().max((ey - ay).abs())
        }) else {
            break;
        };
        let tpos = pxy(target);

        // Cast if in range of any card (max range 6 across kits).
        let dist = {
            let (ax, ay) = pxy(actor);
            (ax - tpos.0).abs().max((ay - tpos.1).abs())
        };
        if dist <= 5 && actor.ap >= 3 {
            let r = client
                .cast_spellcard(CastRequest {
                    battle_id: None,
                    caster: actor.id,
                    card_index: 0,
                    target: Some(Coord {
                        x: tpos.0,
                        y: tpos.1,
                    }),
                })
                .await
                .expect("cast")
                .into_inner();
            if r.accepted {
                casts += 1;
            } else {
                // Out of range or AP: move closer.
                let path = walk_path(pxy(actor), tpos, actor.mp as usize);
                let _ = client
                    .r#move(MoveRequest {
                        battle_id: None,
                        actor: actor.id,
                        path,
                    })
                    .await
                    .expect("move")
                    .into_inner();
            }
        } else {
            let path = walk_path(pxy(actor), tpos, actor.mp as usize);
            let r = client
                .r#move(MoveRequest {
                    battle_id: None,
                    actor: actor.id,
                    path,
                })
                .await
                .expect("move")
                .into_inner();
            let _ = r;
        }
        // End turn to advance.
        let et = client.end_turn(EndTurnRequest { battle_id: None }).await;
        if et.is_err() {
            println!(
                "FIND ENDTURN BUG: player end_turn denied for own entity {}",
                actor.id
            );
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        while let Ok(Some(Ok(_))) =
            tokio::time::timeout(Duration::from_millis(200), stream.next()).await
        {}
    }

    let final_state = client
        .get_state(GetStateRequest { battle_id: None })
        .await
        .expect("final")
        .into_inner();
    dump("FINAL", &final_state);
    println!(
        "STATS casts={} ai_moves={} stalls={} elapsed={:?}s",
        casts,
        ai_moves,
        stalls,
        budget_start.elapsed().as_secs()
    );
    println!("VERDICT scenario={} outcome={}", scenario, outcome);
}
