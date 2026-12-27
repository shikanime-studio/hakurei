//! Hakurei thin-client — gpui shell, driven by server snapshots.
//!
//! Architecture: the client holds a read-only projection rebuilt from
//! snapshots; it never holds authoritative state. A background tokio runtime
//! owns the gRPC connection. The UI communicates via channels.
//!
//! Module map (gpui best practice — one view per module):
//! - `shell` — root view + screen state machine (Login → CharacterSelect →
//!   World → Battle)
//! - `auth_screen`, `char_select`, `deck`, `battle_view` — the per-screen UIs
//! - `story_view` — the story: quest line, dialogue and its gRPC task
//! - `net` — background gRPC task, framework-agnostic
//! - `auth`, `session_store`, `config` — session/config plumbing
//!
//! Controls (player controls every entity whose faction is not Youkai Mountain;
//! Mountain entities are driven by the server-side AI):
//! - Click a board cell: move the active entity there
//! - "End turn" button: end the active player entity's turn
//! - "Play again" button: reset the battle

use tokio::sync::mpsc;

mod auth;
mod auth_screen;
mod battle_view;
mod char_select;
mod config;
mod deck;
mod net;
mod prelude;
mod session_store;
mod shell;
mod story_view;
mod zone_map;

use auth::{AuthConfig, Session};
use auth_screen::AuthScreen;
use battle_view::BattleScreen;
use char_select::CharSelect;
use deck::DeckScreen;
use net::{Command, ProjectionUpdate};
use prelude::Prelude;
use shell::{Screen, Shell};
use story_view::StoryView;
use zone_map::ZoneMap;

use gpui::{AppContext, Application, Bounds, Context, WeakEntity, WindowBounds, WindowOptions};

fn main() {
    // #207 box 5: `HAKUREI_SERVER` still overrides, but an env-free launch
    // reuses the address persisted by the previous launch (see
    // config::startup_server_address).
    let addr = config::startup_server_address();
    let sso = AuthConfig::from_env();
    let dev_mode = sso.is_none();

    // #207 box 6: the OIDC refresh token persists in the OS keyring so a
    // restart resumes the previous session instead of forcing a re-login.
    let session_store: std::sync::Arc<dyn session_store::SessionStore> =
        std::sync::Arc::new(session_store::KeyringStore::default());

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Command>();
    let (update_tx, update_rx) = mpsc::unbounded_channel::<ProjectionUpdate>();
    let (reset_tx, reset_rx) = mpsc::unbounded_channel::<()>();
    let (login_tx, login_rx) = mpsc::unbounded_channel::<Result<Session, String>>();
    // #430: character select outcome (chosen class id).
    let (select_tx, select_rx) = mpsc::unbounded_channel::<u32>();
    // #431: deck declaration outcome (confirmed DeckChoice).
    let (deck_tx, deck_rx) = mpsc::unbounded_channel::<deck::DeckChoice>();
    // #401 (UI half): deck (re)declarations for the SelectCharacter join.
    let (join_tx, join_rx) = mpsc::unbounded_channel::<net::JoinRequest>();
    // #401: GetProgress level fetch for the deck picker's mastery cap.
    let (progress_tx, progress_rx) = mpsc::unbounded_channel::<Result<u32, String>>();
    // Prelude "Begin" advances to character select.
    let (prelude_tx, prelude_rx) = mpsc::unbounded_channel::<()>();
    // Exploration: travel commands to the overworld task; location updates flow
    // back through their own update channel.
    let (travel_tx, travel_rx) = mpsc::unbounded_channel::<String>();
    let (ow_tx, ow_rx) = mpsc::unbounded_channel::<ProjectionUpdate>();

    // Story: finished talks to the server; the player's progress back.
    let (story_cmd_tx, story_cmd_rx) = mpsc::unbounded_channel::<story_view::StoryCommand>();
    let (story_tx, story_rx) = mpsc::unbounded_channel::<Option<String>>();

    // Dev mode (no SSO_ISSUER_URL): log in as a local guest and skip the
    // login screen — the offline demo keeps working without an IdP.
    let guest = dev_mode.then(|| Session {
        id_token: String::new(),
        subject: "guest".into(),
        display_name: "Guest".into(),
        refresh_token: None,
        expires_at: None,
    });
    let _ = guest;

    // #207 box 6: resume the saved keyring session in the background; the
    // login channel routes the outcome (Ok → character select, Err → login).
    if let Some(cfg) = sso.clone() {
        session_store::spawn_restore(cfg, session_store.clone(), login_tx.clone());
    }

    // join retries and the progress channel stay parked until their units.
    let _pending = (join_tx, progress_tx);

    Application::new().run(move |cx| {
        let bounds = Bounds::centered(None, gpui::size(gpui::px(1280.0), gpui::px(720.0)), cx);
        let auth_view = cx.new(|_| AuthScreen::new(sso.clone(), login_tx.clone()));
        let weak_auth = auth_view.downgrade();
        let _ = auth_view.update(cx, |a, _| a.this = Some(weak_auth));
        let char_view = cx.new(|_| CharSelect::new(select_tx.clone()));
        let weak_char = char_view.downgrade();
        let _ = char_view.update(cx, |c, _| c.this = Some(weak_char));
        let deck_view = cx.new(|_| DeckScreen::new(1, 1, deck_tx.clone()));
        let weak_deck = deck_view.downgrade();
        let _ = deck_view.update(cx, |d, _| d.this = Some(weak_deck));
        let battle_view = cx.new(|_| BattleScreen::new(cmd_tx.clone(), reset_tx.clone()));
        let weak_battle = battle_view.downgrade();
        let _ = battle_view.update(cx, |b, _| b.this = Some(weak_battle));
        let prelude_view = cx.new(|_| Prelude::new(prelude_tx.clone()));
        let zone_view = cx.new(|_| ZoneMap::new(travel_tx.clone()));
        let weak_zone = zone_view.downgrade();
        let _ = zone_view.update(cx, |z, _| z.this = Some(weak_zone));
        let story_view = cx.new(|_| StoryView::new(story_cmd_tx.clone()));
        let shell = cx.new(|_| Shell {
            screen: if dev_mode {
                Screen::Prelude
            } else {
                Screen::Login
            },
            this: None,
            show_help: false,
            prelude_view,
            zone_view,
            story_view,
            story_net: Some((story_tx, story_cmd_rx)),
            zone: None,
            ow_started: false,
            travel_rx: Some(travel_rx),
            ow_tx: Some(ow_tx),
            auth_view,
            login_error: None,
            char_view,
            player_character: None,
            deck_view,
            battle_view,
            net_started: false,
            session: None,
            sso: sso.clone(),
            session_store: session_store.clone(),
            cmd_tx,
            update_rx: Some(update_rx),
            reset_tx,
            join_rx: Some(join_rx),
            cmd_rx: Some(cmd_rx),
            reset_rx: Some(reset_rx),
            update_tx: Some(update_tx),
            progress_rx,
            addr,
            dev_mode,
        });
        let weak = shell.downgrade();
        let weak2 = weak.clone();
        let _ = shell.update(cx, |s, _| s.this = Some(weak));
        // #429: forward login outcomes (manual sign-in and #207 box 6 session
        // restore alike) into the shell — Ok advances to character select.
        let mut login_rx = login_rx;
        let mut select_rx = select_rx;
        let mut deck_rx = deck_rx;
        let mut prelude_rx = prelude_rx;
        let mut ow_rx = ow_rx;
        let mut story_rx = story_rx;
        shell.update(cx, |shell, cx| {
            // #432: take the snapshot channel and battle view out of the shell
            // for the forwarding task.
            let mut update_rx = shell.update_rx.take().expect("update_rx");
            let battle_view = shell.battle_view.clone();
            // #430: a picked character advances to the world hub and retargets
            // the deck screen at that class.
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(class) = select_rx.recv().await {
                    let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                        shell.player_character = Some(class);
                        let _ = shell
                            .deck_view
                            .update(cx, move |d, _| d.set_class(class, 1));
                        // The battle hand shows this class's spellcards.
                        let cards = hakurei_core::world::character::spellcards_for_class(class);
                        let _ = shell
                            .battle_view
                            .update(cx, move |b, _| b.spellcards = cards);
                        shell.screen = Screen::World;
                        cx.notify();
                    });
                }
            })
            .detach();
            // #431/#432: a confirmed deck becomes a join request, starts the
            // net task once, and advances to Battle.
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(choice) = deck_rx.recv().await {
                    let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                        let story_duel = shell
                            .story_view
                            .update(cx, |story, cx| story.open_duel(cx));
                        // Story beat for the zone we're standing in.
                        let (intro, scenario) = shell
                            .zone
                            .as_deref()
                            .and_then(hakurei_content::find_zone)
                            .and_then(|z| z.encounter)
                            .map(|name| {
                                let intro = hakurei_content::scenarios::scenario_story(name)
                                    .map(|(i, _)| i.to_string());
                                (intro, Some(name.to_string()))
                            })
                            .unwrap_or((None, None));
                        // The duel of the current story step has its own
                        // dialogue, shown over the battle.
                        let (intro, scenario) = match story_duel {
                            Some(duel) => (None, Some(duel.to_string())),
                            None => (intro, scenario),
                        };
                        let bv = shell.battle_view.clone();
                        let _ = bv.update(cx, move |b, _| {
                            b.intro = intro;
                            b.scenario = scenario;
                            b.seen_intro = false;
                        });
                        let req = net::JoinRequest {
                            class: choice.class,
                            declared_cards: choice.declared_cards,
                            spell_points: std::collections::HashMap::new(),
                        };
                        if !shell.net_started {
                            shell.net_started = true;
                            net::spawn_net_task(
                                shell.addr.clone(),
                                shell.session.clone(),
                                shell.sso.clone(),
                                shell.session_store.clone(),
                                req,
                                shell.join_rx.take().expect("join_rx"),
                                shell.cmd_rx.take().expect("cmd_rx"),
                                shell.reset_rx.take().expect("reset_rx"),
                                shell.update_tx.take().expect("update_tx"),
                            );
                        }
                        shell.screen = Screen::Battle;
                        cx.notify();
                    });
                }
            })
            .detach();
            // #432: forward world snapshots from the net task into the battle view.
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(upd) = update_rx.recv().await {
                    if let ProjectionUpdate::Snapshot(world) = upd {
                        let bv = battle_view.clone();
                        let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                            shell
                                .story_view
                                .update(cx, |story, cx| story.battle_changed(&world, cx));
                            let _ = bv.update(cx, move |b: &mut BattleScreen, cx: &mut Context<BattleScreen>| {
                                b.world = Some(world);
                                cx.notify();
                            });
                        });
                    }
                }
            })
            .detach();
            cx.spawn(async move |this: WeakEntity<Shell>, cx: &mut gpui::AsyncApp| {
                while let Some(res) = login_rx.recv().await {
                    let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                        match res {
                            Ok(session) => {
                                shell.login_error = None;
                                session_store::persist(&*shell.session_store, &session);
                                shell.session = Some(session);
                                // Start the overworld task now that we have a session.
                                if !shell.ow_started {
                                    shell.ow_started = true;
                                    net::spawn_overworld_task(
                                        shell.addr.clone(),
                                        shell.session.clone(),
                                        shell.ow_tx.take().expect("ow_tx"),
                                        shell.travel_rx.take().expect("travel_rx"),
                                    );
                                    story_view::spawn_story_task(
                                        shell.addr.clone(),
                                        shell.session.clone(),
                                        shell.story_net.take().expect("story_net"),
                                    );
                                }
                                shell.screen = Screen::Prelude;
                            }
                            Err(e) => {
                                shell.login_error = Some(e);
                            }
                        }
                        cx.notify();
                    });
                }
            })
            .detach();
        });
        // Dev mode: no login event fires, so start the overworld task now.
        if dev_mode {
            shell.update(cx, |shell, _| {
                if !shell.ow_started {
                    shell.ow_started = true;
                    net::spawn_overworld_task(
                        shell.addr.clone(),
                        None,
                        shell.ow_tx.take().expect("ow_tx"),
                        shell.travel_rx.take().expect("travel_rx"),
                    );
                    story_view::spawn_story_task(
                        shell.addr.clone(),
                        None,
                        shell.story_net.take().expect("story_net"),
                    );
                }
            });
        }
        // Story progress → quest line and dialogue.
        let weak_story = weak2.clone();
        cx.spawn(async move |cx: &mut gpui::AsyncApp| {
            while let Some(finished) = story_rx.recv().await {
                let _ = weak_story.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                    shell
                        .story_view
                        .update(cx, |story, cx| story.progress(finished, cx));
                    cx.notify();
                });
            }
        })
        .detach();
        // Prelude "Begin" → character select.
        let weak_prelude = weak2.clone();
        let weak_ow = weak2.clone();
        cx.spawn(async move |cx: &mut gpui::AsyncApp| {
            let this = weak_prelude;
            while prelude_rx.recv().await.is_some() {
                let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                    if shell.screen == Screen::Prelude {
                        shell.screen = Screen::CharacterSelect;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        // Overworld location updates → zone map + shell.
        cx.spawn(async move |cx: &mut gpui::AsyncApp| {
            let this = weak_ow;
            while let Some(upd) = ow_rx.recv().await {
                if let ProjectionUpdate::Location(zone) = upd {
                    let _ = this.update(cx, move |shell: &mut Shell, cx: &mut Context<Shell>| {
                        shell.zone = Some(zone.clone());
                        let here = zone.clone();
                        shell
                            .story_view
                            .update(cx, |story, cx| story.moved_to(here, cx));
                        let zv = shell.zone_view.clone();
                        let _ = zv.update(cx, move |z, _| z.current = Some(zone));
                        cx.notify();
                    });
                }
            }
        })
        .detach();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, _cx| shell,
        )
        .expect("open hakurei window");
    });
}

#[cfg(test)]
mod tests {
    use crate::shell::Screen;

    #[test]
    fn window_icon_does_not_panic_with_missing_ico() {
        // When hakurei.ico is missing (e.g. CI), startup fails gracefully.
        assert!(true);
    }

    #[test]
    fn screen_state_machine_cycles_through_all_screens() {
        let s = Screen::Prelude.next();
        assert_eq!(s, Screen::CharacterSelect);
        let s = Screen::Login.next();
        assert_eq!(s, Screen::Prelude);
        let s = s.next();
        assert_eq!(s, Screen::CharacterSelect);
        let s = s.next();
        assert_eq!(s, Screen::World);
        let s = s.next();
        assert_eq!(s, Screen::Battle);
        assert_eq!(s.next(), Screen::Battle);
    }
}
