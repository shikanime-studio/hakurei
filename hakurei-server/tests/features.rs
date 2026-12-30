//! What a player can and cannot do while a feature is switched off.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::*;
use hakurei_content::{Objective, Step, catalog, steps};
use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_core::world::sim::kit_for_tier;
use hakurei_gameserver::Game as _;
use hakurei_script_host::Scripts;
use hakurei_server::ServerState;
use hakurei_server::battle::Battle;
use hakurei_server::battles::{BattleRules, Effect};
use hakurei_server::cluster::Cluster;
use hakurei_server::sheet::CharacterSheet;
use hakurei_server::world::battle_service_server::BattleService;
use hakurei_server::world::feature_service_server::FeatureService;
use hakurei_server::world::lobby_service_server::LobbyService;
use hakurei_server::world::overworld_service_server::OverworldService;
use hakurei_server::world::social_service_server::SocialService;
use hakurei_server::world::story_service_server::StoryService;
use hakurei_server::world::trade_service_server::TradeService;
use hakurei_server::world::{
    AcceptFriendRequest, AgreeTradeRequest, AnswerGuildRequest, AnswerInvitationRequest,
    AnswerTradeRequest, AskFriendRequest, AskTradeRequest, CancelTradeRequest, Feature,
    FinishTalkRequest, FoundGuildRequest, GetFeaturesRequest, GetFriendsRequest, GetGuildRequest,
    GetProfileRequest, InviteRequest, InviteToGuildRequest, LeaveGroupRequest, LeaveGuildRequest,
    LookAroundRequest, Nearby, OfferTradeRequest, Player, RemoveFriendRequest,
    RemoveFromGuildRequest, RenameRequest, ResetRequest, SayRequest, SelectCharacterRequest,
    SetGuildRankRequest, Stack, StoryProgress, say_request::To,
};
use tonic::{Code, Response, Status};

async fn operated() -> (ServerState, Switches) {
    let switches = Switches::default();
    let features = switches.features().await;
    let mut server = ServerState::with_features(None, Duration::ZERO, Cluster::alone(), features);
    server.practice_scenario = Some("skirmish".into());
    (server, switches)
}

/// The server refused because of the switch, and not for another reason.
fn is_off<T>(answer: Result<Response<T>, Status>, feature: &str) {
    let refused = answer.err().expect("the feature is off");
    assert_eq!(refused.code(), Code::FailedPrecondition);
    let why = format!("switched off for now: {feature}");
    assert_eq!(refused.message(), why);
}

fn fight(spell_points: &[(u32, u32)], battle_id: Option<u64>) -> SelectCharacterRequest {
    SelectCharacterRequest {
        class: if battle_id.is_some() { MARISA } else { REIMU },
        spell_points: spell_points.iter().copied().collect(),
        battle_id,
        ..Default::default()
    }
}

/// Somebody in the game.
async fn arrive(server: &ServerState, name: &str) -> (String, Player) {
    let subject = player(name);
    let look = req(&subject, LookAroundRequest {});
    server.overworld_service().look_around(look).await.unwrap();
    let me = req(&subject, GetProfileRequest {});
    let me = server.social_service().get_profile(me).await.unwrap();
    (subject, me.into_inner())
}

#[tokio::test]
async fn players_are_told_what_is_off() {
    let (server, switches) = operated().await;
    let off = async || {
        let ask = req("a", GetFeaturesRequest {});
        let told = server.feature_service().get_features(ask).await.unwrap();
        told.into_inner().off().collect::<Vec<_>>()
    };
    assert_eq!(off().await, []);
    switches.set(Feature::Trading, false);
    switches.set(Feature::Chat, false);
    assert_eq!(off().await, [Feature::Chat, Feature::Trading]);
    switches.set(Feature::Chat, true);
    assert_eq!(off().await, [Feature::Trading]);

    let ask = req("a", GetFeaturesRequest {});
    let told = server.feature_service().get_features(ask).await.unwrap();
    let version = hakurei_content::catalog().version();
    assert_eq!(told.into_inner().content_version, version);
}

#[tokio::test]
async fn nothing_new_among_players_but_every_way_out() {
    let (server, switches) = operated().await;
    let ((a, am), (b, bm)) = (arrive(&server, "a").await, arrive(&server, "b").await);
    let social = server.social_service();
    let invite = |name: &str| InviteRequest { name: name.into() };
    let befriend = |name: &str| AskFriendRequest { name: name.into() };

    // Begun while everything was on.
    social.invite(req(&a, invite(&bm.name))).await.unwrap();
    social
        .ask_friend(req(&a, befriend(&bm.name)))
        .await
        .unwrap();
    for feature in [
        Feature::Chat,
        Feature::Renaming,
        Feature::Groups,
        Feature::Friends,
        Feature::Guilds,
    ] {
        switches.set(feature, false);
    }

    let to = Some(To::Nearby(Nearby {}));
    let text = "hello".to_string();
    is_off(social.say(req(&a, SayRequest { text, to })).await, "chat");
    let name = "Kosuzu".to_string();
    is_off(
        social.rename(req(&a, RenameRequest { name })).await,
        "renaming",
    );
    is_off(social.invite(req(&b, invite(&am.name))).await, "groups");
    let answer = |accept| AnswerInvitationRequest {
        from: am.number,
        accept,
    };
    is_off(
        social.answer_invitation(req(&b, answer(true))).await,
        "groups",
    );
    social
        .answer_invitation(req(&b, answer(false)))
        .await
        .unwrap();
    social
        .leave_group(req(&b, LeaveGroupRequest {}))
        .await
        .unwrap();

    is_off(
        social.ask_friend(req(&b, befriend(&am.name))).await,
        "friends",
    );
    let number = am.number;
    let accept = AcceptFriendRequest { number };
    is_off(social.accept_friend(req(&b, accept)).await, "friends");
    let seen = social.get_friends(req(&b, GetFriendsRequest {})).await;
    assert_eq!(seen.unwrap().into_inner().requests.len(), 1);
    let refuse = req(&b, RemoveFriendRequest { number });
    social.remove_friend(refuse).await.unwrap();

    let found = |name: &str| FoundGuildRequest { name: name.into() };
    is_off(
        social.found_guild(req(&a, found("Bunbunmaru"))).await,
        "guilds",
    );
    let ask = InviteToGuildRequest {
        name: bm.name.clone(),
    };
    is_off(social.invite_to_guild(req(&a, ask)).await, "guilds");
    let join = AnswerGuildRequest {
        guild: 1,
        accept: true,
    };
    is_off(social.answer_guild(req(&a, join)).await, "guilds");
    let remove = RemoveFromGuildRequest { number };
    is_off(social.remove_from_guild(req(&b, remove)).await, "guilds");
    let rank = SetGuildRankRequest { number, rank: 1 };
    is_off(social.set_guild_rank(req(&b, rank)).await, "guilds");
    social.get_guild(req(&a, GetGuildRequest {})).await.unwrap();
    switches.set(Feature::Guilds, true);
    let name = format!("Guild {}", am.number + 100);
    social.found_guild(req(&a, found(&name))).await.unwrap();
    switches.set(Feature::Guilds, false);
    let left = social.leave_guild(req(&a, LeaveGuildRequest {})).await;
    assert_eq!(left.unwrap().into_inner().name, "");
}

#[tokio::test]
async fn walking_and_seeing_others() {
    let (server, switches) = operated().await;
    let ((a, _), _) = (arrive(&server, "a").await, arrive(&server, "b").await);
    let around = async || {
        let look = req(&a, LookAroundRequest {});
        let around = server.overworld_service().look_around(look).await;
        around.unwrap().into_inner()
    };
    assert_eq!(around().await.others.len(), 1);
    switches.set(Feature::NearbyPlayers, false);
    switches.set(Feature::Walking, false);
    let here = around().await;
    assert_eq!(here.others, []);
    let cell = here.here.unwrap().cell.unwrap();
    let refused = walk(&server, &a, (cell.x, cell.y)).await;
    is_off(refused.map(Response::new), "walking");
}

#[tokio::test]
async fn a_running_duel_outlives_its_switch() {
    let (server, switches) = operated().await;
    let id = start(&server, "a", REIMU).await;
    switches.set(Feature::Duels, false);
    let lobby = server.lobby_service();
    is_off(
        lobby.select_character(req("a", fight(&[], None))).await,
        "duels",
    );
    let again = ResetRequest { battle_id: id };
    let reset = server.battle_service().reset(req("a", again)).await;
    reset.expect("the duel that runs is still the player's");
    assert_eq!(state(&server, id).await.winner, None);

    // Joining is a switch of its own.
    switches.set(Feature::SharedDuels, false);
    let join = || req("b", fight(&[], Some(id)));
    is_off(lobby.select_character(join()).await, "shared duels");
    switches.set(Feature::SharedDuels, true);
    lobby.select_character(join()).await.unwrap();
}

#[tokio::test]
async fn the_story_waits_and_its_places_stay_open() {
    let (server, switches) = operated().await;
    let talk = |step: &str| req("a", FinishTalkRequest { step: step.into() });
    switches.set(Feature::Story, false);
    walk_to(&server, "a", "shrine_reimu").await;
    let story = server.story_service();
    is_off(story.finish_talk(talk("shrine_ledger")).await, "story");
    switches.set(Feature::Story, true);
    let told = story.finish_talk(talk("shrine_ledger")).await.unwrap();
    let finished_step = Some("shrine_ledger".to_string());
    assert_eq!(told.into_inner(), StoryProgress { finished_step });

    // The next step is a duel. Without the story, a duel there is not its duel.
    walk_to(&server, "a", "forest_marisa").await;
    let step = async || {
        let id = start(&server, "a", REIMU).await;
        let view = server.battles.view(id).await.unwrap().state;
        view.borrow().story_step.clone()
    };
    assert_eq!(step().await.as_deref(), Some("forest_double"));
    switches.set(Feature::Story, false);
    assert_eq!(step().await, None);
}

#[tokio::test]
async fn content_packs_wait_and_the_old_game_goes_on() {
    let (mut server, switches) = operated().await;
    server.practice_scenario = Some("eientei_moon".into());
    let scripted = async || {
        let id = start(&server, "a", REIMU).await;
        let view = server.battles.view(id).await.unwrap().state;
        let entities = view.borrow().world.entities.clone();
        entities.values().any(|e| e.script.is_some())
    };
    assert!(scripted().await);
    switches.set(Feature::BossScripts, false);
    assert!(!scripted().await);

    switches.set(Feature::ContentPacks, false);
    let duel = req("a", fight(&[], None));
    let refused = server.lobby_service().select_character(duel).await;
    is_off(refused, "content packs");
    server.practice_scenario = Some("bamboo_forest".into());
    start(&server, "a", REIMU).await;

    // The story stops where the pack takes over.
    let story = server.story_service();
    let talk = |step: &Step| {
        req(
            "b",
            FinishTalkRequest {
                step: step.id.into(),
            },
        )
    };
    for step in steps() {
        let Objective::Talk = step.objective else {
            server.story.credit_in_memory("b", step.id);
            continue;
        };
        walk_to(&server, "b", step.place).await;
        if catalog().is_packed(step.id) {
            is_off(story.finish_talk(talk(step)).await, "content packs");
            switches.set(Feature::ContentPacks, true);
            story.finish_talk(talk(step)).await.unwrap();
            return;
        }
        story.finish_talk(talk(step)).await.unwrap();
    }
    panic!("no pack has a story");
}

#[tokio::test]
async fn new_duels_leave_out_what_is_off() {
    let (mut server, switches) = operated().await;
    server.practice_scenario = Some("scarlet_devil_mansion".into());
    let sheet = CharacterSheet {
        level: 3,
        xp: 300,
        spell_points: HashMap::from([("Dream Seal".to_string(), 2)]),
        ..Default::default()
    };
    server.sheets.save("a", &sheet).await.unwrap();
    let losing = CharacterSheet {
        losses: HashMap::from([("scarlet_devil_mansion".to_string(), 4)]),
        ..sheet
    };
    server.sheets.save("b", &losing).await.unwrap();
    // Reimu's first card, whether anybody counters, and the enemies' HP.
    let duel = async |subject: &str| {
        let world = state(&server, start(&server, subject, REIMU).await).await;
        let reimu = world.entities.iter().find(|e| e.class == REIMU).unwrap();
        let counters = world.entities.iter().any(|e| e.counter.is_some());
        let foes = world.entities.iter().filter(|e| e.faction > 1);
        let hp: u32 = foes.map(|e| e.max_hp).sum();
        (reimu.spellcards[0].power, counters, hp)
    };
    let (strong, counters, hp) = duel("a").await;
    assert!(counters);
    let eased = duel("b").await.2;
    assert!(eased < hp, "{eased} of {hp}");

    switches.set(Feature::EnemyEasing, false);
    assert_eq!(duel("b").await, (strong, true, hp));
    switches.set(Feature::BossCounters, false);
    let practice = start(&server, "a", REIMU).await;
    let reset = req(
        "a",
        ResetRequest {
            battle_id: practice,
        },
    );
    server.battle_service().reset(reset).await.unwrap();
    let again = state(&server, practice).await;
    assert!(again.entities.iter().all(|e| e.counter.is_none()));
    switches.set(Feature::SpellPoints, false);
    let (plain, counters, _) = duel("a").await;
    assert!(plain < strong && !counters);
    let build = req("a", fight(&[(0, 1)], None));
    let refused = server.lobby_service().select_character(build).await;
    is_off(refused, "spell points");
    let kept = server.sheets.load("a").await.unwrap();
    assert_eq!(kept.spell_points["Dream Seal"], 2, "nothing is lost");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn trades_freeze_and_wins_bring_nothing() {
    let pool = hakurei_server::db::connect().await.unwrap();
    let pool = pool.expect("DATABASE_URL is not set");
    let switches = Switches::default();
    let features = switches.features().await;
    let alone = Cluster::alone();
    let server = ServerState::with_features(Some(pool.clone()), Duration::ZERO, alone, features);
    let ((a, am), (b, bm)) = (arrive(&server, "a").await, arrive(&server, "b").await);

    let rules = BattleRules {
        ai_pace: Duration::ZERO,
        sheets: server.sheets.clone(),
        story: server.story.clone(),
        locations: server.locations.clone(),
        features: server.features.clone(),
        scripts: Scripts::default(),
    };
    let world = hakurei_content::find_scenario("misty_lake")
        .build()
        .unwrap();
    let kit = kit_for_tier(REIMU, 1);
    let (mut battle, _) = Battle::new("misty_lake", world, &a, REIMU, kit).unwrap();
    battle.state.encounter = true;
    let won = async || {
        let outcome = BattleOutcome {
            outcome: Outcome::Win,
            scenario: "misty_lake".into(),
        };
        let ended = Effect::Ended([(a.clone(), outcome)].into());
        let mut db = pool.acquire().await.unwrap();
        let settled = rules.settle(1, &battle, &ended, Some(&mut db)).await;
        settled.unwrap();
        let xp = server.sheets.load(&a).await.unwrap().xp;
        (
            xp,
            server.bags.load(&a).await.unwrap().values().sum::<u32>(),
        )
    };
    switches.set(Feature::Experience, false);
    switches.set(Feature::Materials, false);
    assert_eq!(won().await, (0, 0));
    switches.set(Feature::Materials, true);
    assert_eq!(won().await, (0, 12));
    switches.set(Feature::Experience, true);
    assert_eq!(won().await, (100, 24), "as much as for the first win");

    let trade = server.trade_service();
    let ask = |name: &str| AskTradeRequest { name: name.into() };
    let accept = AnswerTradeRequest {
        from: am.number,
        accept: true,
    };
    let offer = || OfferTradeRequest {
        items: vec![Stack {
            item: "lake_ice".into(),
            count: 1,
        }],
    };
    trade.ask_trade(req(&a, ask(&bm.name))).await.unwrap();
    switches.set(Feature::Trading, false);
    is_off(trade.answer_trade(req(&b, accept)).await, "trading");
    switches.set(Feature::Trading, true);
    trade.answer_trade(req(&b, accept)).await.unwrap();
    let seen = trade.offer_trade(req(&a, offer())).await.unwrap();
    let revision = seen.into_inner().revision;
    let agree = || AgreeTradeRequest { revision };
    trade.agree_trade(req(&a, agree())).await.unwrap();

    switches.set(Feature::Trading, false);
    is_off(trade.agree_trade(req(&b, agree())).await, "trading");
    is_off(trade.offer_trade(req(&a, offer())).await, "trading");
    is_off(trade.ask_trade(req(&b, ask(&am.name))).await, "trading");
    let cancel = req(&b, CancelTradeRequest {});
    let over = trade.cancel_trade(cancel).await.unwrap().into_inner();
    assert_eq!(over.with, None);
    let kept: u32 = server.bags.load(&a).await.unwrap().values().sum();
    assert_eq!(kept, 24, "nothing changed hands");
}
