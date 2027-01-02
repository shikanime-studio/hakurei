//! Hakurei thin-client — gpui shell, driven by server snapshots.
//!
//! Architecture: the client holds a read-only projection rebuilt from
//! snapshots; it never holds authoritative state. A background tokio runtime
//! owns the gRPC connection. The UI communicates via channels.
//!
//! Module map (gpui best practice — one view per module):
//! - `shell` — root view + screen state machine (Login → Prelude →
//!   CharacterSelect → World ⇄ Deck → Battle → World)
//! - `auth_screen`, `char_select`, `deck`, `battle_view` — the per-screen UIs
//! - `zone_map`, `zone_art` — the open world: walking, and how a zone looks
//! - `windows`, `icons` — the bar, the windows it opens and the settings
//! - `chat`, `text_input` — what players say, and the field they type in
//! - `group`, `friends`, `guild`, `player_menu` — those the player belongs to, and
//!   what to do with a player
//! - `story_view` — the story: goal, dialogue and its gRPC task
//! - `world_link` — background gRPC task for the overworld
//! - `social_link` — background gRPC task for names, chat and groups
//! - `net` — background gRPC task for battles, framework-agnostic
//! - `content` — the pictures and fonts, which are files beside the program
//! - `config` — what the client remembers. Signing in is in `hakurei-login`

// A double click opens no terminal behind the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crate::ranking::RankingWindow;
use tokio::sync::mpsc;

mod art;
mod auth_screen;
mod bag;
mod battle_view;
mod board;
mod buildings;
mod char_select;
mod chat;
mod config;
mod content;
mod contests;
mod danmaku;
mod deck;
mod diorama;
mod errands;
mod friends;
mod ground;
mod group;
mod guild;
mod icons;
mod incident;
mod market;
mod net;
mod newspaper;
mod people;
mod plants;
mod player_menu;
mod prelude;
mod ranking;
mod relief;
mod report;
mod scenery;
mod shell;
mod social_link;
mod stances;
mod story_view;
mod text_input;
mod theme;
mod windows;
mod world_link;
mod zone_art;
mod zone_map;

use std::sync::{Arc, RwLock};

use hakurei_login::{AuthConfig, Session, session_store};

use auth_screen::AuthScreen;
use bag::BagWindow;
use battle_view::BattleScreen;
use char_select::CharSelect;
use chat::Chat;
use contests::ContestWindow;
use deck::DeckScreen;
use friends::FriendsWindow;
use group::GroupPanel;
use guild::GuildWindow;
use market::MarketWindow;
use newspaper::NewspaperWindow;
use prelude::Prelude;
use report::ReportWindow;
use shell::{GivingUp, Screen, Shell};
use story_view::StoryView;
use zone_map::ZoneMap;

use gpui::{
    App, AppContext, Bounds, Context, Entity, TitlebarOptions, WindowBounds, WindowOptions,
};

/// Pass everything a channel delivers to the shell.
fn forward<T: 'static>(
    shell: &Entity<Shell>,
    cx: &mut App,
    mut messages: mpsc::UnboundedReceiver<T>,
    handle: fn(&mut Shell, T, &mut Context<Shell>),
) {
    shell.update(cx, |_, cx| {
        cx.spawn(async move |shell, cx| {
            while let Some(message) = messages.recv().await {
                let handled = shell.update(cx, |shell, cx| {
                    handle(shell, message, cx);
                    cx.notify();
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();
    });
}

fn main() {
    // A game with a broken pack is still a game, but its server may refuse it.
    if let Err(e) = hakurei_content::load() {
        eprintln!("content packs: {e}");
        hakurei_content::load_without_packs();
    }
    // #207 box 5: `HAKUREI_SERVER` still overrides, but an env-free launch
    // reuses the address persisted by the previous launch (see
    // config::startup).
    let config = config::startup();
    let addr = config.server_address.clone();
    let sso = AuthConfig::from_env();
    // Without SSO_ISSUER_URL, the player is a local guest and skips the login
    // screen.
    let dev_mode = sso.is_none();

    // #207 box 6: the OIDC refresh token persists in the OS keyring so a
    // restart resumes the previous session instead of forcing a re-login.
    let session_store: Arc<dyn session_store::SessionStore> =
        Arc::new(session_store::KeyringStore::default());

    let (login_tx, login_rx) = mpsc::unbounded_channel::<Result<Session, String>>();
    let (prelude_tx, prelude_rx) = mpsc::unbounded_channel();
    let (select_tx, select_rx) = mpsc::unbounded_channel();
    let (world_tx, world_rx) = mpsc::unbounded_channel();
    let (world_update_tx, world_update_rx) = mpsc::unbounded_channel();
    let (challenge_tx, challenge_rx) = mpsc::unbounded_channel();
    let (story_tx, story_rx) = mpsc::unbounded_channel();
    let (progress_tx, progress_rx) = mpsc::unbounded_channel();
    let (social_tx, social_rx) = mpsc::unbounded_channel();
    let (social_update_tx, social_update_rx) = mpsc::unbounded_channel();
    let (picked_tx, picked_rx) = mpsc::unbounded_channel();
    let (reported_tx, reported_rx) = mpsc::unbounded_channel();
    let (joining_tx, joining_rx) = mpsc::unbounded_channel();
    let (deck_tx, deck_rx) = mpsc::unbounded_channel();
    let (join_tx, join_rx) = mpsc::unbounded_channel();
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (again_tx, again_rx) = mpsc::unbounded_channel();
    let (leave_tx, leave_rx) = mpsc::unbounded_channel();
    let (looking_tx, looking_rx) = mpsc::unbounded_channel();
    let (update_tx, update_rx) = mpsc::unbounded_channel();

    // #207 box 6: resume the saved keyring session in the background; the
    // login channel routes the outcome (Ok → prelude, Err → login).
    if let Some(cfg) = sso.clone() {
        session_store::spawn_restore(cfg, session_store.clone(), login_tx.clone());
    }

    // Both connections read the bearer token from here. The world link signs
    // in and keeps it fresh.
    let token: net::TokenSlot = Arc::new(RwLock::new(None));
    net::spawn_net_task(addr.clone(), token.clone(), join_rx, cmd_rx, update_tx);
    let (store, cfg) = (session_store.clone(), sso.clone());
    let mut enter_world: Option<Box<dyn FnOnce(Option<Session>)>> =
        Some(Box::new(move |session| {
            *token.write().unwrap() = session.as_ref().map(|s| s.id_token.clone());
            story_view::spawn(addr.clone(), token.clone(), story_rx, progress_tx);
            social_link::spawn(addr.clone(), token.clone(), social_rx, social_update_tx);
            world_link::spawn(addr, token, session, cfg, store, world_rx, world_update_tx);
        }));
    if dev_mode && let Some(enter_world) = enter_world.take() {
        enter_world(None);
    }

    gpui_platform::application().run(move |cx: &mut App| {
        theme::init(cx);
        text_input::init(cx);
        let auth_view = cx.new(|_| AuthScreen::new(sso, login_tx));
        auth_view.update(cx, |v, cx| v.this = Some(cx.weak_entity()));
        let char_view = cx.new(|_| CharSelect::new(select_tx));
        char_view.update(cx, |v, cx| v.this = Some(cx.weak_entity()));
        let deck_view = cx.new(|_| DeckScreen::new(config.decks.clone(), deck_tx));
        let battle_view = cx.new(|_| BattleScreen::new(cmd_tx.clone(), again_tx, leave_tx));
        battle_view.update(cx, |v, cx| v.this = Some(cx.weak_entity()));
        let prelude_view = cx.new(|_| Prelude::new(prelude_tx));
        let zone_view = cx.new(|_| {
            ZoneMap::new(
                world_tx.clone(),
                challenge_tx,
                picked_tx.clone(),
                social_tx.clone(),
            )
        });
        let story_view = cx.new(|_| StoryView::new(story_tx));
        zone_view.update(cx, |z, _| z.story = Some(story_view.clone()));
        let chat_view = cx.new(|cx| Chat::new(social_tx.clone(), picked_tx.clone(), cx));
        let friends_view =
            cx.new(|cx| FriendsWindow::new(social_tx.clone(), picked_tx.clone(), cx));
        let guild_view = cx.new(|cx| GuildWindow::new(social_tx.clone(), picked_tx.clone(), cx));
        let report_view = cx.new(|cx| ReportWindow::new(social_tx.clone(), reported_tx, cx));
        let bag_view = cx.new(|_| BagWindow::new(social_tx.clone()));
        let market_view = cx.new(|cx| MarketWindow::new(social_tx.clone(), cx));
        let ranking_view = cx.new(|_| RankingWindow::new(looking_tx));
        let contest_view = cx.new(|_| ContestWindow::new(social_tx.clone()));
        let newspaper_view = cx.new(|_| NewspaperWindow::new(social_tx.clone()));
        let group_view = cx.new(|_| GroupPanel::new(social_tx.clone(), picked_tx, joining_tx));
        let shell = cx.new(|cx| Shell {
            screen: if dev_mode {
                Screen::Prelude
            } else {
                Screen::Login
            },
            window: None,
            focus: cx.focus_handle(),
            over: cx.focus_handle(),
            was_over: None,
            config,
            signed_in: false,
            prelude_view,
            zone_view,
            story_view,
            chat_view,
            group_view,
            friends_view,
            guild_view,
            bag_view,
            market_view,
            newspaper_view,
            contest_view,
            ranking_view,
            leaders: Vec::new(),
            incident: Default::default(),
            report_view,
            picked: None,
            sure_block: false,
            off: Vec::new(),
            other_content: false,
            company: shell::Company::Own,
            social_tx,
            auth_view,
            login_error: None,
            char_view,
            deck_view,
            battle_view,
            class: hakurei_core::world::REIMU,
            level: 1,
            xp: 0,
            scenario: "skirmish",
            join_error: None,
            offline: false,
            giving_up: GivingUp::No,
            enter_world,
            session_store,
            world_tx,
            join_tx,
            cmd_tx,
        });
        forward(&shell, cx, login_rx, Shell::sign_in_ended);
        forward(&shell, cx, prelude_rx, Shell::prelude_read);
        forward(&shell, cx, select_rx, Shell::character_picked);
        forward(&shell, cx, world_update_rx, Shell::world_changed);
        forward(&shell, cx, progress_rx, Shell::story_changed);
        forward(&shell, cx, social_update_rx, Shell::social_changed);
        forward(&shell, cx, picked_rx, Shell::player_picked);
        forward(&shell, cx, reported_rx, |shell, (), cx| {
            shell.close_window(cx)
        });
        forward(&shell, cx, joining_rx, Shell::join_friend);
        forward(&shell, cx, challenge_rx, Shell::challenged);
        forward(&shell, cx, deck_rx, Shell::deck_declared);
        forward(&shell, cx, update_rx, Shell::battle_changed);
        forward(&shell, cx, again_rx, Shell::fight_again);
        forward(&shell, cx, leave_rx, Shell::battle_left);
        forward(&shell, cx, looking_rx, Shell::look_for_duel);

        let full_screen = shell.read(cx).config.full_screen;
        let bounds = Bounds::centered(None, gpui::size(gpui::px(1280.0), gpui::px(720.0)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(match full_screen {
                    true => WindowBounds::Fullscreen(bounds),
                    false => WindowBounds::Windowed(bounds),
                }),
                titlebar: Some(TitlebarOptions {
                    title: Some("Hakurei".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, _cx| shell,
        );
        cx.spawn(async move |_| {
            if let Err(e) = opened.await {
                eprintln!("no window: {e}");
                std::process::exit(1);
            }
        })
        .detach();
    });
}
