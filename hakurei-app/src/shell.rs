//! Root view: window chrome + screen state machine. Composition root wiring
//! (channels, net task) lives in main.rs; each screen is its own module.

use tokio::sync::mpsc;

use crate::auth::Session;
use crate::auth_screen::AuthScreen;
use crate::battle_view::BattleScreen;
use crate::char_select::CharSelect;
use crate::deck::{DeckChoice, DeckScreen};
use crate::net::{Command, Join, JoinRequest, ProjectionUpdate};
use crate::prelude::Prelude;
use crate::story_view::{StoryView, goal_line};
use crate::world_link::{WorldCommand, WorldUpdate};
use crate::zone_map::ZoneMap;

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, WeakEntity,
};
use hakurei_content::{Place, PlaceKind};

/// The gpui-side screen state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Prelude,
    Login,
    CharacterSelect,
    /// Walking through Gensokyo.
    World,
    /// Declaring the deck for the encounter the player challenges.
    Deck,
    Battle,
}

/// Giving up a battle takes two clicks and an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GivingUp {
    No,
    Asked,
    /// Until the server answers, its reports can still name the old battle.
    Sent,
}

/// Root view: holds the per-screen views and moves between them. main.rs feeds
/// it what the other views and the network tasks report.
pub struct Shell {
    pub screen: Screen,
    pub this: Option<WeakEntity<Shell>>,
    /// Help overlay visible (? button top-right toggles it).
    pub show_help: bool,
    pub prelude_view: gpui::Entity<Prelude>,
    pub zone_view: gpui::Entity<ZoneMap>,
    /// The quest line in the world, and the dialogue over any screen.
    pub story_view: gpui::Entity<StoryView>,
    pub auth_view: gpui::Entity<AuthScreen>,
    /// Last login outcome error (shown on the login screen).
    pub login_error: Option<String>,
    pub char_view: gpui::Entity<CharSelect>,
    pub deck_view: gpui::Entity<DeckScreen>,
    pub battle_view: gpui::Entity<BattleScreen>,
    /// The class picked on the character select screen.
    pub class: u32,
    /// The player's level, which sets the size of the deck.
    pub level: u32,
    /// The scenario of the encounter the player challenges.
    pub scenario: &'static str,
    /// Why the server refused the last deck.
    pub join_error: Option<String>,
    /// The server does not answer.
    pub offline: bool,
    pub giving_up: GivingUp,
    /// Connects to the overworld. Taken once the player is signed in.
    pub enter_world: Option<Box<dyn FnOnce(Option<Session>)>>,
    pub session_store: std::sync::Arc<dyn crate::session_store::SessionStore>,
    pub world_tx: mpsc::UnboundedSender<WorldCommand>,
    pub join_tx: mpsc::UnboundedSender<Join>,
    pub cmd_tx: mpsc::UnboundedSender<Command>,
}

impl Shell {
    pub fn signed_in(&mut self, outcome: Result<Session, String>, _: &mut Context<Self>) {
        match outcome {
            Ok(session) => {
                self.login_error = None;
                crate::session_store::persist(&*self.session_store, &session);
                if let Some(enter_world) = self.enter_world.take() {
                    enter_world(Some(session));
                }
                self.screen = Screen::Prelude;
            }
            Err(e) => self.login_error = Some(e),
        }
    }

    pub fn prelude_read(&mut self, (): (), _: &mut Context<Self>) {
        if self.screen == Screen::Prelude {
            self.screen = Screen::CharacterSelect;
        }
    }

    pub fn character_picked(&mut self, class: u32, cx: &mut Context<Self>) {
        self.class = class;
        self.zone_view.update(cx, |z, _| z.set_character(class));
        self.screen = Screen::World;
    }

    pub fn world_changed(&mut self, update: WorldUpdate, cx: &mut Context<Self>) {
        let mut unfinished = None;
        match &update {
            WorldUpdate::Level(level) => {
                // The last win can have widened the deck being declared.
                if self.level != *level && self.screen == Screen::Deck {
                    let class = self.class;
                    self.deck_view.update(cx, |d, _| d.set_class(class, *level));
                }
                self.level = *level;
            }
            WorldUpdate::Offline(_) => self.offline = true,
            WorldUpdate::Arrived(_) | WorldUpdate::Refused(_) | WorldUpdate::Unanswered
                if self.giving_up == GivingUp::Sent =>
            {
                self.giving_up = GivingUp::No;
            }
            WorldUpdate::Here(here) => {
                if std::mem::take(&mut self.offline) {
                    self.join_error = None;
                }
                unfinished = here.battle_id;
            }
            _ => {}
        }
        if let WorldUpdate::Arrived(at) | WorldUpdate::Here(at) = &update {
            let place = hakurei_content::find_place(&at.place_id).map(|(_, place)| place);
            self.story_view.update(cx, |s, cx| s.moved_to(place, cx));
        }
        self.zone_view.update(cx, |z, cx| {
            z.apply(update);
            cx.notify();
        });
        if let Some(battle) = unfinished
            && matches!(self.screen, Screen::World | Screen::Deck)
            && self.giving_up == GivingUp::No
        {
            let scenario = self
                .story_view
                .update(cx, |s, _| s.resume_duel())
                .or_else(|| self.zone_view.read(cx).encounter())
                .unwrap_or(self.scenario);
            self.enter_battle(scenario, Join::Back(battle), cx);
        }
    }

    fn enter_battle(&mut self, scenario: &'static str, join: Join, cx: &mut Context<Self>) {
        self.scenario = scenario;
        self.giving_up = GivingUp::No;
        self.battle_view.update(cx, |b, _| {
            b.open(scenario);
            if matches!(join, Join::Back(_)) {
                // Its opening was read before.
                b.intro = None;
            }
        });
        let _ = self.join_tx.send(join);
        self.screen = Screen::Battle;
    }

    /// The first click asks, the second one gives up.
    fn give_up(&mut self, cx: &mut Context<Self>) {
        if self.giving_up == GivingUp::No {
            self.giving_up = GivingUp::Asked;
        } else {
            let _ = self.world_tx.send(WorldCommand::GiveUp);
            self.battle_left((), cx);
            self.giving_up = GivingUp::Sent;
        }
        cx.notify();
    }

    pub fn story_changed(&mut self, finished: Option<String>, cx: &mut Context<Self>) {
        let goal = self.story_view.update(cx, |s, cx| {
            s.progress(finished, cx);
            s.goal()
        });
        self.zone_view.update(cx, |z, cx| {
            z.set_goal(goal);
            cx.notify();
        });
    }

    /// The player challenges the encounter they stand at, or whoever the story
    /// has them duel there.
    pub fn challenged(&mut self, place: &'static Place, cx: &mut Context<Self>) {
        let scenario = match (self.story_view.read(cx).duel_at(place), place.kind) {
            (Some(duel), _) => duel,
            (None, PlaceKind::Encounter { scenario }) => scenario,
            _ => {
                let why = "There is nobody left to fight here.";
                self.zone_view.update(cx, |z, _| z.notify(why.into()));
                return;
            }
        };
        self.declare_for(scenario, cx);
    }

    /// The player finished a battle and challenges whoever is there now: a duel
    /// of the story is fought only until it is won.
    pub fn fight_again(&mut self, (): (), cx: &mut Context<Self>) {
        self.battle_left((), cx);
        if let Some(place) = self.story_view.read(cx).place() {
            self.challenged(place, cx);
        }
    }

    fn declare_for(&mut self, scenario: &'static str, cx: &mut Context<Self>) {
        self.scenario = scenario;
        self.join_error = None;
        let (class, level) = (self.class, self.level);
        self.deck_view.update(cx, |d, _| d.set_class(class, level));
        self.screen = Screen::Deck;
    }

    pub fn deck_declared(&mut self, choice: DeckChoice, cx: &mut Context<Self>) {
        let join = JoinRequest {
            class: choice.class,
            declared_cards: choice.declared_cards,
            spell_points: std::collections::HashMap::new(),
        };
        self.enter_battle(self.scenario, Join::New(join), cx);
        if self.story_view.update(cx, |s, cx| s.open_duel(cx)) {
            // The story has its own dialogue for this duel.
            self.battle_view.update(cx, |b, _| b.intro = None);
        }
    }

    pub fn battle_changed(&mut self, update: ProjectionUpdate, cx: &mut Context<Self>) {
        match update {
            ProjectionUpdate::Snapshot(world) => {
                self.story_view
                    .update(cx, |s, cx| s.battle_changed(&world, cx));
                self.battle_view.update(cx, |b, cx| {
                    b.set_world(world);
                    cx.notify();
                });
            }
            ProjectionUpdate::Joined(_) => {}
            ProjectionUpdate::Offline => self.battle_view.update(cx, |b, cx| {
                b.set_notice(Some("Connection lost. Trying again…".into()));
                cx.notify();
            }),
            ProjectionUpdate::Lost => {
                self.battle_left((), cx);
                let why = "The server lost this battle.";
                self.zone_view.update(cx, |z, _| z.notify(why.into()));
            }
            ProjectionUpdate::JoinFailed(why) => {
                self.join_error = Some(why);
                self.screen = Screen::Deck;
            }
        }
    }

    /// Back to the world, where the battle may have moved the player.
    pub fn battle_left(&mut self, (): (), _: &mut Context<Self>) {
        self.giving_up = GivingUp::No;
        let _ = self.cmd_tx.send(Command::Leave);
        let _ = self.world_tx.send(WorldCommand::Return);
        self.screen = Screen::World;
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = self.this.clone();
        let this_toggle = this.clone();
        let show_help = self.show_help;
        let body: gpui::AnyElement = match self.screen {
            Screen::Login => gpui::div()
                .size_full()
                .flex()
                .flex_col()
                .child(self.auth_view.clone())
                .child(if let Some(err) = &self.login_error {
                    gpui::div()
                        .p_2()
                        .text_sm()
                        .text_color(gpui::rgb(0xff6666))
                        .child(format!("Session restore failed: {err}"))
                        .into_any_element()
                } else {
                    gpui::div().into_any_element()
                })
                .into_any_element(),
            Screen::CharacterSelect => gpui::div()
                .size_full()
                .child(self.char_view.clone())
                .into_any_element(),
            Screen::World => gpui::div()
                .size_full()
                .flex()
                .flex_col()
                .child(goal_line(&self.story_view, cx))
                .child(
                    gpui::div()
                        .flex_1()
                        .min_h_0()
                        // The land goes on past the edge of the screen.
                        .overflow_hidden()
                        .child(self.zone_view.clone()),
                )
                .into_any_element(),
            Screen::Deck => gpui::div()
                .size_full()
                .relative()
                .child(self.deck_view.clone())
                .child(
                    gpui::div()
                        .id("deck-back")
                        .absolute()
                        .top_4()
                        .left_4()
                        .px_4()
                        .py_2()
                        .border_1()
                        .border_color(gpui::rgb(0x888888))
                        .cursor_pointer()
                        .child("Back to the world")
                        .on_click(cx.listener(|shell, _, _, cx| {
                            shell.screen = Screen::World;
                            cx.notify();
                        })),
                )
                .children(self.join_error.as_ref().map(|why| {
                    gpui::div()
                        .absolute()
                        .bottom_4()
                        .left_0()
                        .right_0()
                        .text_center()
                        .text_color(gpui::rgb(0xff6666))
                        .child(format!("The battle did not start: {why}"))
                }))
                .into_any_element(),
            Screen::Battle => gpui::div()
                .size_full()
                .relative()
                .child(self.battle_view.clone())
                .children(self.battle_view.read(cx).running().then(|| {
                    gpui::div()
                        .id("give-up")
                        .occlude()
                        .absolute()
                        .top_4()
                        .left_4()
                        .px_4()
                        .py_2()
                        .border_1()
                        .border_color(gpui::rgb(0x888888))
                        .cursor_pointer()
                        .child(match self.giving_up {
                            GivingUp::Asked => "Really give up? You lose.",
                            _ => "Give up",
                        })
                        .on_click(cx.listener(|shell, _, _, cx| shell.give_up(cx)))
                }))
                .into_any_element(),
            Screen::Prelude => gpui::div()
                .size_full()
                .child(self.prelude_view.clone())
                .into_any_element(),
        };
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .bg(gpui::rgb(0x191b1f))
            .text_color(gpui::rgb(0xf0f0f0))
            .child(body)
            .child(self.story_view.clone())
            .child(
                // ? button, top-right, drawn over every screen.
                gpui::div()
                    .id("help-toggle")
                    .occlude()
                    .absolute()
                    .top_2()
                    .right_2()
                    .w(gpui::px(32.0))
                    .h(gpui::px(32.0))
                    .border_1()
                    .border_color(gpui::rgb(0x888888))
                    .bg(gpui::rgba(0x15131be0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_sm()
                    .child("?")
                    .on_click(move |_, _, cx| {
                        if let Some(this) = this_toggle.clone() {
                            let _ = this.update(cx, move |shell, cx| {
                                shell.show_help = !shell.show_help;
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(if show_help {
                help_overlay(this)
            } else {
                gpui::div().into_any_element()
            })
    }
}

/// How-to-play overlay (shown by the ? button).
fn help_overlay(this: Option<WeakEntity<Shell>>) -> gpui::AnyElement {
    let lines: &[&str] = &[
        "How to play",
        "",
        "1. WALK: click the ground or a person. Click the map of Gensokyo to walk far away.",
        "2. FIGHT: walk up to somebody on a red cell, challenge them, and declare your deck.",
        "3. In battle, the acting character is highlighted in the turn order on top.",
        "4. MOVE: click a blue cell — your entity walks there (costs MP).",
        "5. CAST: click a card in your hand at the bottom, then click a red cell — the spell fires there (costs AP). Orange cells are the blast area.",
        "6. Click \"End turn\" when done. The server AI plays its turn.",
        "7. Reduce the enemy entities to 0 HP to win. If you lose or give up, you wake up at the shrine. If you close the game, the battle waits for you.",
    ];
    let children: Vec<gpui::AnyElement> = lines
        .iter()
        .map(|l| {
            gpui::div()
                .text_sm()
                .text_color(if l.is_empty() {
                    gpui::rgb(0x191b1f)
                } else {
                    gpui::rgb(0xf0f0f0)
                })
                .child(l.to_string())
                .into_any_element()
        })
        .collect();
    gpui::div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(gpui::rgba(0x000000cc))
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::div()
                .w(gpui::px(520.0))
                .p_6()
                .border_1()
                .border_color(gpui::rgb(0x888888))
                .rounded_lg()
                .bg(gpui::rgb(0x1d2026))
                .flex()
                .flex_col()
                .gap_1()
                .children(children)
                .child(
                    gpui::div()
                        .id("help-close")
                        .mt_3()
                        .px_4()
                        .py_2()
                        .border_1()
                        .border_color(gpui::rgb(0x66ccff))
                        .cursor_pointer()
                        .child("Got it")
                        .on_click(move |_, _, cx| {
                            if let Some(this) = this.clone() {
                                let _ = this.update(cx, move |shell, cx| {
                                    shell.show_help = false;
                                    cx.notify();
                                });
                            }
                        }),
                ),
        )
        .into_any_element()
}
