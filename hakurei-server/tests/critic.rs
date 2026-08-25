//! Adversarial playtest over live gRPC. Prints observations; avoids hard asserts
//! so one failure doesn't abort the remaining checks.
//!
//! Run: HAKUREI_TEST_ADDR=http://127.0.0.1:50135 cargo test -p hakurei-server \
//!        --target x86_64-pc-windows-gnu --test critic -- --nocapture

use std::time::{Duration, Instant};

use hakurei_server::world::battle_service_client::BattleServiceClient;
use hakurei_server::world::{
    CastRequest, Coord, EndTurnRequest, GetStateRequest, MoveRequest, SubscribeRequest, World,
};
use tokio_stream::StreamExt;

fn pos(e: &hakurei_server::world::EntityState) -> (i32, i32) {
    e.pos.as_ref().map(|p| (p.x, p.y)).unwrap_or((-999, -999))
}

fn dump(tag: &str, w: &World) {
    println!(
        "[{}] tick={} active={} winner={:?} {}x{}",
        tag, w.tick, w.active_entity, w.winner, w.width, w.height
    );
    for e in &w.entities {
        println!(
            "    ent{} class={} faction={} pos=({},{}) hp={}/{} ap={} mp={} alive={}",
            e.id,
            e.class,
            e.faction,
            pos(e).0,
            pos(e).1,
            e.hp,
            e.max_hp,
            e.ap,
            e.mp,
            e.alive
        );
    }
}

fn cheb(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

fn orth_path(from: (i32, i32), to: (i32, i32), max_steps: usize, x_first: bool) -> Vec<Coord> {
    let mut path = Vec::new();
    let (mut x, mut y) = from;
    let steps = max_steps.min(64);
    for _ in 0..steps {
        if x_first {
            if x != to.0 {
                x += (to.0 - x).signum();
            } else if y != to.1 {
                y += (to.1 - y).signum();
            } else {
                break;
            }
        } else if y != to.1 {
            y += (to.1 - y).signum();
        } else if x != to.0 {
            x += (to.0 - x).signum();
        } else {
            break;
        }
        path.push(Coord { x, y });
    }
    path
}

#[tokio::test]
async fn critic_adversarial_playtest() {
    let started = Instant::now();
    let addr =
        std::env::var("HAKUREI_TEST_ADDR").unwrap_or_else(|_| "http://127.0.0.1:50135".into());
    let client = match BattleServiceClient::connect(addr.clone()).await {
        Ok(c) => c,
        Err(_) => {
            eprintln!(
                "critic_adversarial_playtest: no server at {addr} (set HAKUREI_TEST_ADDR); skipping"
            );
            return;
        }
    };
    let mut client = client;

    // ---------- CHECK 1: subscribe snapshot ----------
    let mut stream = client
        .subscribe(SubscribeRequest { battle_id: None })
        .await
        .expect("subscribe RPC")
        .into_inner();
    let w0 = tokio::time::timeout(Duration::from_secs(5), stream.next())
        .await
        .expect("first snapshot timeout")
        .expect("stream ended")
        .expect("grpc error");
    dump("CHECK1-FIRST-SNAPSHOT", &w0);
    println!(
        "CHECK1 summary: entities={} (expect 4) all_hp100={} all_ap_gt0={} all_mp_gt0={}",
        w0.entities.len(),
        w0.entities.iter().all(|e| e.hp == 100),
        w0.entities.iter().all(|e| e.ap > 0),
        w0.entities.iter().all(|e| e.mp > 0),
    );

    let active0 = w0.active_entity;
    let wrong_actor = if active0 == 0 { 1u32 } else { 0u32 };

    // ---------- CHECK 2: move by non-active entity ----------
    let wrong = w0.entities.iter().find(|e| e.id == wrong_actor).unwrap();
    let wp = pos(wrong);
    let mut p = orth_path(wp, (wp.0 + 1, wp.1), 1, true);
    if p.is_empty() {
        p = orth_path(wp, (wp.0, wp.1 + 1), 1, false);
    }
    let r2 = client
        .r#move(MoveRequest {
            battle_id: None,
            actor: wrong_actor,
            path: p.clone(),
        })
        .await
        .expect("move RPC");
    let r2 = r2.into_inner();
    println!(
        "CHECK2 out-of-turn move actor={} path={:?} -> accepted={} (EXPECT false)",
        wrong_actor,
        p.iter().map(|c| (c.x, c.y)).collect::<Vec<_>>(),
        r2.accepted
    );

    // ---------- CHECK 3: path longer than MP budget ----------
    let st = client
        .get_state(GetStateRequest { battle_id: None })
        .await
        .expect("state")
        .into_inner();
    let me = st
        .entities
        .iter()
        .find(|e| e.id == st.active_entity)
        .unwrap();
    let mp0 = pos(me);
    let mp_budget = me.mp as usize;
    let long: Vec<Coord> = (1..=(mp_budget as i32 + 8))
        .map(|d| Coord {
            x: mp0.0 + d,
            y: mp0.1,
        })
        .collect();
    let r3 = client
        .r#move(MoveRequest {
            battle_id: None,
            actor: st.active_entity,
            path: long.clone(),
        })
        .await
        .expect("move RPC")
        .into_inner();
    println!(
        "CHECK3 overbudget move actor={} mp={} pathlen={} -> accepted={} (EXPECT false)",
        st.active_entity,
        mp_budget,
        long.len(),
        r3.accepted
    );

    // ---------- CHECK 4: move onto occupied cell ----------
    let mut st = client
        .get_state(GetStateRequest { battle_id: None })
        .await
        .expect("state")
        .into_inner();
    // End turns until a player-faction entity is active: ownership denies
    // moves for AI entities by design (#15/#20), which is not what this
    // check exercises.
    while st
        .entities
        .iter()
        .find(|e| e.id == st.active_entity)
        .map(|e| e.faction == 2)
        .unwrap_or(false)
    {
        let _ = client
            .end_turn(EndTurnRequest { battle_id: None })
            .await
            .expect("end_turn to reach a player turn");
        tokio::time::sleep(Duration::from_millis(700)).await;
        st = client
            .get_state(GetStateRequest { battle_id: None })
            .await
            .expect("state")
            .into_inner();
    }
    let me = st
        .entities
        .iter()
        .find(|e| e.id == st.active_entity)
        .unwrap();
    let other = st
        .entities
        .iter()
        .find(|e| e.alive && e.id != me.id && e.faction != 2)
        .unwrap();
    let occ = pos(other);
    let path_occ = orth_path(pos(me), occ, me.mp as usize, true);
    let r4 = client
        .r#move(MoveRequest {
            battle_id: None,
            actor: me.id,
            path: path_occ.clone(),
        })
        .await
        .expect("move RPC")
        .into_inner();
    println!(
        "CHECK4 move onto occupied cell ({}, {}) actor={} pathlen={} -> accepted={} (EXPECT false)",
        occ.0,
        occ.1,
        me.id,
        path_occ.len(),
        r4.accepted
    );
    let st4 = client
        .get_state(GetStateRequest { battle_id: None })
        .await
        .expect("state")
        .into_inner();
    let me_now = st4
        .entities
        .iter()
        .find(|e| e.id == me.id)
        .unwrap()
        .pos
        .as_ref()
        .map(|p| (p.x, p.y));
    println!(
        "CHECK4 verify: actor {} actual pos now {:?} (must NOT be ({},{}))",
        me.id, me_now, occ.0, occ.1
    );

    // ---------- CHECK 5+6: fight loop ----------
    let deadline = started + Duration::from_secs(150);
    let mut rounds = 0usize;
    let mut casts_ok = 0usize;
    let mut casts_rejected = 0usize;
    let mut hp_seen: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut ai_moves = 0usize;
    let mut ai_casts = 0usize;

    loop {
        rounds += 1;
        if rounds > 80 || Instant::now() > deadline {
            println!("FIGHT loop budget exhausted (rounds={})", rounds);
            break;
        }
        let st = client
            .get_state(GetStateRequest { battle_id: None })
            .await
            .expect("state")
            .into_inner();
        if let Some(w) = st.winner {
            println!("FIGHT winner set after {} rounds: winner={}", rounds, w);
            dump("WINNER-STATE", &st);
            break;
        }
        let act = st.active_entity;
        let actor = st.entities.iter().find(|e| e.id == act).unwrap().clone();
        let cirno = st
            .entities
            .iter()
            .find(|e| e.faction == 2 && e.alive)
            .cloned();
        let cirno = match cirno {
            Some(c) => c,
            None => {
                println!("FIGHT no alive cirno left but winner not set?!");
                dump("NO-CIRNO", &st);
                break;
            }
        };

        if actor.faction == 2 {
            // AI is active: observe what it does, then hand turn onward.
            let before = pos(&actor);
            let hp_players_before: Vec<(u32, u32)> = st
                .entities
                .iter()
                .filter(|e| e.faction != 2)
                .map(|e| (e.id, e.hp))
                .collect();
            // NOTE (critic finding #2): ending an AI entity's turn is
            // PermissionDenied by design — only the AI driver can advance it.
            // The AI normally acts within its driver tick; if it stalls, no
            // human can force the turn forward (see report).
            match client.end_turn(EndTurnRequest { battle_id: None }).await {
                Ok(resp) => {
                    let _ = resp.into_inner();
                }
                Err(status_err) => {
                    println!("AI-OBS end_turn denied as designed: {}", status_err);
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    while let Ok(Some(Ok(w))) =
                        tokio::time::timeout(Duration::from_millis(250), stream.next()).await
                    {
                        dump("AIFRAME", &w);
                    }
                    continue;
                }
            }
            tokio::time::sleep(Duration::from_millis(900)).await;
            while let Ok(Some(Ok(w))) =
                tokio::time::timeout(Duration::from_millis(250), stream.next()).await
            {
                dump("AIFRAME", &w);
            }
            let st2 = client
                .get_state(GetStateRequest { battle_id: None })
                .await
                .expect("state")
                .into_inner();
            let ai_after = st2.entities.iter().find(|e| e.id == act).unwrap();
            if pos(ai_after) != before {
                ai_moves += 1;
                println!(
                    "AI-OBS ent{} moved ({},{})->({},{})",
                    act,
                    before.0,
                    before.1,
                    pos(ai_after).0,
                    pos(ai_after).1
                );
            } else {
                println!("AI-OBS ent{} stayed at ({},{})", act, before.0, before.1);
            }
            for (id, hp) in &hp_players_before {
                let now = st2.entities.iter().find(|e| e.id == *id).unwrap().hp;
                if now < *hp {
                    ai_casts += 1;
                    println!(
                        "AI-OBS ent{} cast: player ent{} hp {}->{}",
                        act, id, hp, now
                    );
                }
            }
            continue;
        }

        // Player entity is active.
        let target = pos(&cirno);
        let from = pos(&actor);
        let dist = cheb(from, target);
        if dist <= 4 && actor.ap > 0 {
            let hp_before = cirno.hp;
            let cast = client
                .cast_spellcard(CastRequest {
                    battle_id: None,
                    caster: actor.id,
                    card_index: 0,
                    target: Some(Coord {
                        x: target.0,
                        y: target.1,
                    }),
                })
                .await
                .expect("cast RPC")
                .into_inner();
            tokio::time::sleep(Duration::from_millis(400)).await;
            while let Ok(Some(Ok(w))) =
                tokio::time::timeout(Duration::from_millis(200), stream.next()).await
            {
                dump("CASTFRAME", &w);
            }
            let st2 = client
                .get_state(GetStateRequest { battle_id: None })
                .await
                .expect("state")
                .into_inner();
            let c_now = st2.entities.iter().find(|e| e.id == cirno.id).unwrap();
            if cast.accepted {
                casts_ok += 1;
                println!(
                    "CAST ent{} -> cirno ent{} at ({},{}): accepted=true hp {}->{}",
                    actor.id, cirno.id, target.0, target.1, hp_before, c_now.hp
                );
            } else {
                casts_rejected += 1;
                println!(
                    "CAST ent{} -> cirno ent{} at ({},{}): accepted=false (dist={} ap={})",
                    actor.id, cirno.id, target.0, target.1, dist, actor.ap
                );
            }
            // NOTE (critic finding #2): ending an AI entity's turn is
            // PermissionDenied by design — only the AI driver can advance it.
            // The AI normally acts within its driver tick; if it stalls, no
            // human can force the turn forward (see report).
            match client.end_turn(EndTurnRequest { battle_id: None }).await {
                Ok(resp) => {
                    let _ = resp.into_inner();
                }
                Err(status_err) => {
                    println!("AI-OBS end_turn denied as designed: {}", status_err);
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    while let Ok(Some(Ok(w))) =
                        tokio::time::timeout(Duration::from_millis(250), stream.next()).await
                    {
                        dump("AIFRAME", &w);
                    }
                    continue;
                }
            }
            tokio::time::sleep(Duration::from_millis(600)).await;
            while let Ok(Some(Ok(w))) =
                tokio::time::timeout(Duration::from_millis(250), stream.next()).await
            {
                dump("POSTCAST-AI", &w);
            }
            continue;
        }

        // Move toward the cirno.
        let pathf = orth_path(from, target, actor.mp as usize, true);
        let mv = client
            .r#move(MoveRequest {
                battle_id: None,
                actor: actor.id,
                path: pathf.clone(),
            })
            .await
            .expect("move RPC")
            .into_inner();
        if !mv.accepted {
            let pathg = orth_path(from, target, actor.mp as usize, false);
            let mv2 = client
                .r#move(MoveRequest {
                    battle_id: None,
                    actor: actor.id,
                    path: pathg.clone(),
                })
                .await
                .expect("move RPC")
                .into_inner();
            println!(
                "MOVE actor={} x-first rejected; y-first pathlen={} accepted={}",
                actor.id,
                pathg.len(),
                mv2.accepted
            );
        } else {
            println!(
                "MOVE actor={} pathlen={} accepted=true",
                actor.id,
                pathf.len()
            );
        }
        let _ = client
            .end_turn(EndTurnRequest { battle_id: None })
            .await
            .expect("end_turn")
            .into_inner();
        tokio::time::sleep(Duration::from_millis(600)).await;
        while let Ok(Some(Ok(w))) =
            tokio::time::timeout(Duration::from_millis(250), stream.next()).await
        {
            dump("MOVEFRAME", &w);
        }
    }

    // Track hp history sanity
    let stf = client
        .get_state(GetStateRequest { battle_id: None })
        .await
        .expect("state")
        .into_inner();
    for e in &stf.entities {
        let prev = hp_seen.insert(e.id, e.hp);
        println!("HP-TRACK ent{} hp={} (prev={:?})", e.id, e.hp, prev);
    }
    println!(
        "FIGHT-STATS rounds={} casts_ok={} casts_rejected={} ai_moves={} ai_casts={}",
        rounds, casts_ok, casts_rejected, ai_moves, ai_casts
    );

    // ---------- CHECK 6b: commands after winner ----------
    if stf.winner.is_some() {
        let m = client
            .r#move(MoveRequest {
                battle_id: None,
                actor: 0,
                path: vec![Coord { x: 0, y: 1 }],
            })
            .await
            .expect("move after win")
            .into_inner();
        let c = client
            .cast_spellcard(CastRequest {
                battle_id: None,
                caster: 0,
                card_index: 0,
                target: Some(Coord { x: 1, y: 1 }),
            })
            .await
            .expect("cast after win")
            .into_inner();
        let t = client
            .end_turn(EndTurnRequest { battle_id: None })
            .await
            .expect("end_turn after win")
            .into_inner();
        println!(
            "CHECK6B post-winner: move.accepted={} cast.accepted={} endturn.accepted={} (EXPECT all false)",
            m.accepted, c.accepted, t.accepted
        );
    } else {
        println!("CHECK6B skipped: no winner within budget");
    }
    println!("PLAYTEST DONE in {:?} total", started.elapsed());
}
