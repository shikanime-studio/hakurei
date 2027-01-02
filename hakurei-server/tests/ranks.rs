//! Ranked duels: two strangers find each other, and their ratings change.

mod common;

use std::collections::HashSet;
use std::time::Duration;

use common::*;
use hakurei_content::{FIRST_RATING, RANKED_LEVEL};
use hakurei_gameserver::pg::Pool;
use hakurei_server::ServerState;
use hakurei_server::cluster::Cluster;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::rank_service_server::RankService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::{
    BlockPlayerRequest, Feature, GetLocationRequest, GetProfileRequest, GetRankingRequest,
    GiveUpRequest, LookAroundRequest, RankedPlayer, Ranking, SelectCharacterRequest,
};
use tokio::sync::{Mutex, MutexGuard};
use tonic::{Code, Status};

/// Everybody who waits can meet everybody, so one test runs at a time.
static ALONE: Mutex<()> = Mutex::const_new(());

/// Two servers with one database, where nobody waits for a duel.
async fn servers() -> (MutexGuard<'static, ()>, Pool, [ServerState; 2]) {
    let alone = ALONE.lock().await;
    let pool = hakurei_server::db::connect().await.unwrap();
    let pool = pool.expect("DATABASE_URL is not set");
    let clear = sqlx::query("DELETE FROM ranked_wait");
    clear.execute(&pool).await.unwrap();
    let server = || ServerState::new(Some(pool.clone()), Duration::ZERO, Cluster::alone());
    let servers = [server(), server()];
    (alone, pool, servers)
}

/// Somebody at the shrine, and their number.
async fn around(server: &ServerState) -> (String, u64) {
    let subject = player("r");
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let me = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(me).await.unwrap();
    (subject, me.into_inner().number)
}

fn ranked() -> SelectCharacterRequest {
    SelectCharacterRequest {
        class: REIMU,
        ranked: true,
        ..Default::default()
    }
}

async fn select(
    server: &ServerState,
    subject: &str,
    request: SelectCharacterRequest,
) -> Result<u64, Status> {
    let lobby = server.lobby_service();
    let joined = lobby.select_character(req(subject, request)).await?;
    Ok(joined.into_inner().battle_id)
}

async fn look_for(server: &ServerState, subject: &str) -> u64 {
    select(server, subject, ranked()).await.unwrap()
}

async fn give_up(server: &ServerState, subject: &str) {
    let request = req(subject, GiveUpRequest {});
    server.overworld_service().give_up(request).await.unwrap();
}

async fn ranking(server: &ServerState, subject: &str) -> Ranking {
    let request = req(subject, GetRankingRequest {});
    let ranking = server.rank_service().get_ranking(request).await;
    ranking.unwrap().into_inner()
}

async fn own(server: &ServerState, subject: &str) -> RankedPlayer {
    ranking(server, subject).await.own.unwrap()
}

async fn battle_of(server: &ServerState, subject: &str) -> Option<u64> {
    let request = req(subject, GetLocationRequest {});
    let there = server.overworld_service().get_location(request).await;
    there.unwrap().into_inner().battle_id
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn two_strangers_find_each_other() {
    let (_alone, _, [here, there]) = servers().await;
    let ((a, a_number), (b, _)) = (around(&here).await, around(&here).await);
    // Far from each other, and one where nobody else may fight.
    walk_to(&here, &b, "mansion_hall").await;
    let new = own(&here, &a).await;
    assert_eq!((new.rating, new.place), (FIRST_RATING, 0));
    assert!(!ranking(&here, &b).await.waiting);

    let battle = look_for(&here, &a).await;
    let waits = state(&here, battle).await;
    assert!(waits.ranked && waits.waiting && waits.time_left_ms > Some(170_000));
    assert!(ranking(&here, &b).await.waiting);
    assert!(!ranking(&here, &a).await.waiting, "nobody meets themselves");

    assert_eq!(look_for(&there, &b).await, battle);
    let begun = state(&there, battle).await;
    assert!(!begun.waiting && begun.sparring);
    // Neither has the one card that their own level allows.
    assert!(begun.entities.iter().all(|e| e.spellcards.len() == 3));
    assert_eq!(battle_of(&here, &b).await, Some(battle));
    assert!(!ranking(&here, &b).await.waiting);

    give_up(&here, &b).await;
    let (winner, loser) = (own(&here, &a).await, own(&there, &b).await);
    assert_eq!((winner.rating, winner.won, winner.lost), (1016, 1, 0));
    assert_eq!((loser.rating, loser.won, loser.lost), (984, 0, 1));
    assert!(loser.place > winner.place && winner.place > 0);
    assert_eq!(battle_of(&here, &a).await, None);
    assert_eq!(winner.player.unwrap().number, a_number);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn who_comes_at_the_same_moment_meets() {
    let (_alone, _, servers) = servers().await;
    let mut players = Vec::new();
    for _ in 0..6 {
        players.push(around(&servers[0]).await.0);
    }
    let looking = players.iter().enumerate().map(|(i, subject)| {
        let (server, subject) = (servers[i % 2].clone(), subject.clone());
        tokio::spawn(async move { select(&server, &subject, ranked()).await })
    });
    let mut battles = Vec::new();
    for looking in looking.collect::<Vec<_>>() {
        battles.push(looking.await.unwrap().unwrap());
    }
    let different: HashSet<_> = battles.iter().collect();
    assert_eq!(different.len(), 3, "{battles:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn the_nearest_in_rating_comes_first() {
    let (_alone, pool, [server, _]) = servers().await;
    let ((low, low_number), (high, high_number)) = (around(&server).await, around(&server).await);
    let (new, _) = around(&server).await;
    // They wait for each other's likes, as if both had come long ago.
    let mut battles = Vec::new();
    for (subject, number, rating) in [(&low, low_number, 700), (&high, high_number, 1100)] {
        sqlx::query("INSERT INTO rank (player, rating) VALUES ($1, $2)")
            .bind(number as i64)
            .bind(rating)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE ranked_wait SET since = since - interval '1 hour'")
            .execute(&pool)
            .await
            .unwrap();
        battles.push(look_for(&server, subject).await);
    }
    sqlx::query("UPDATE ranked_wait SET since = now()")
        .execute(&pool)
        .await
        .unwrap();
    // Nobody picks the easier one.
    let easy = SelectCharacterRequest {
        battle_id: Some(battles[0]),
        ..ranked()
    };
    let picked = select(&server, &new, easy).await.unwrap_err();
    assert_eq!(picked.code(), Code::PermissionDenied);
    let sneaky = SelectCharacterRequest {
        battle_id: Some(battles[0]),
        ranked: false,
        ..ranked()
    };
    let sneaky = select(&server, &new, sneaky).await.unwrap_err();
    assert_eq!(sneaky.code(), Code::PermissionDenied);
    assert_eq!(look_for(&server, &new).await, battles[1]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn blocked_players_do_not_meet() {
    let (_alone, _, [server, _]) = servers().await;
    let ((a, a_number), (b, _)) = (around(&server).await, around(&server).await);
    let block = req(&b, BlockPlayerRequest { number: a_number });
    server.social_service().block_player(block).await.unwrap();
    let battle = look_for(&server, &a).await;
    assert!(!ranking(&server, &b).await.waiting);
    assert_ne!(look_for(&server, &b).await, battle);

    // Who stops looking is free again, and nothing has happened.
    give_up(&server, &a).await;
    assert!(state(&server, battle).await.called_off);
    assert_eq!(battle_of(&server, &a).await, None);
    assert_eq!(own(&server, &a).await.place, 0);
    let (c, _) = around(&server).await;
    give_up(&server, &b).await;
    assert!(!ranking(&server, &c).await.waiting);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn two_friends_cannot_lift_each_other_all_day() {
    let (_alone, _, [server, _]) = servers().await;
    let ((a, _), (b, _)) = (around(&server).await, around(&server).await);
    for _ in 0..4 {
        assert_eq!(
            look_for(&server, &a).await,
            look_for(&server, &b).await,
            "they still may play"
        );
        give_up(&server, &b).await;
    }
    let (winner, loser) = (own(&server, &a).await, own(&server, &b).await);
    assert_eq!((winner.won, loser.lost), (3, 3));
    assert_eq!(winner.rating + loser.rating, 2 * FIRST_RATING);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs DATABASE_URL"]
async fn ranked_duels_can_be_switched_off() {
    let (_alone, pool, _) = servers().await;
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool), Duration::ZERO, alone, features);
    let (subject, _) = around(&server).await;
    let item = SelectCharacterRequest {
        item: "paper_ward".into(),
        ..ranked()
    };
    let item = select(&server, &subject, item).await.unwrap_err();
    assert_eq!(item.code(), Code::FailedPrecondition);
    switches.set(Feature::RankedDuels, false);
    let off = select(&server, &subject, ranked()).await.unwrap_err();
    assert_eq!(off.code(), Code::FailedPrecondition);
    let request = req(&subject, GetRankingRequest {});
    let ranking = server.rank_service().get_ranking(request).await;
    assert_eq!(ranking.unwrap_err().code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn without_a_database_nobody_is_ranked() {
    let server = ServerState::new(None, Duration::ZERO, Cluster::alone());
    let refused = select(&server, "nobody", ranked()).await.unwrap_err();
    assert_eq!(refused.code(), Code::FailedPrecondition);
    assert!(ranking(&server, "nobody").await.best.is_empty());
}

/// Both seats win about as often when the server plays them, over all pairs of decks.
#[test]
fn neither_seat_is_better() {
    use hakurei_content::{SPAR_GUEST, SPAR_HOST, sparring_ground};
    use hakurei_core::progression::{kit_tier_for_level, resolve_declared_kit};
    use hakurei_core::world::{FACTION_HAKUREI, ai, character::spellcards_for_class};

    let decks: Vec<_> = [REIMU, MARISA]
        .into_iter()
        .flat_map(|class| {
            let names = spellcards_for_class(class)
                .into_iter()
                .map(|c| c.name.to_string());
            let names: Vec<String> = names.collect();
            let n = names.len();
            let triples = (0..n).flat_map(move |a| {
                (a + 1..n).flat_map(move |b| (b + 1..n).map(move |c| [a, b, c]))
            });
            triples
                .map(move |t| {
                    let deck = t.map(|i| names[i].clone());
                    let tier = kit_tier_for_level(RANKED_LEVEL);
                    (class, resolve_declared_kit(class, tier, &deck).unwrap())
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let (mut host_wins, mut guest_wins, mut draws) = (0, 0, 0);
    for (host, host_kit) in decks.iter() {
        for (guest, guest_kit) in decks.iter() {
            let mut world = sparring_ground(*host, *guest);
            world.equip(SPAR_HOST, host_kit.clone());
            world.equip(SPAR_GUEST, guest_kit.clone());
            for _ in 0..200 {
                if world.is_over() {
                    break;
                }
                world = ai::play_turn(world);
            }
            match world.winner {
                Some(FACTION_HAKUREI) => host_wins += 1,
                Some(_) => guest_wins += 1,
                None => draws += 1,
            }
        }
    }
    println!("{} decks: {host_wins} {guest_wins} {draws}", decks.len());
    let share = f64::from(host_wins) / f64::from(host_wins + guest_wins);
    assert!(
        (0.45..0.55).contains(&share),
        "the second seat wins {share:.2}"
    );
}
