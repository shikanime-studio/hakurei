//! Root view: window chrome + screen state machine. Composition root wiring
//! (channels, net task) lives in main.rs; each screen is its own module.

use tokio::sync::mpsc;

use crate::auth_screen::AuthScreen;
use crate::bag::BagWindow;
use crate::battle_view::BattleScreen;
use crate::char_select::CharSelect;
use crate::chat::Chat;
use crate::config::AppConfig;
use crate::contests::{ContestWindow, leaders};
use crate::deck::{DeckChoice, DeckScreen};
use crate::friends::FriendsWindow;
use crate::group::{GroupPanel, Joining};
use crate::guild::GuildWindow;
use crate::incident;
use crate::market::MarketWindow;
use crate::net::{Command, Join, JoinRequest, ProjectionUpdate};
use crate::newspaper::NewspaperWindow;
use crate::player_menu::Picked;
use crate::prelude::Prelude;
use crate::ranking::RankingWindow;
use crate::report::ReportWindow;
use crate::social_link::{SocialCommand, SocialUpdate};
use crate::story_view::{StoryView, goal_panel};
use crate::theme;
use crate::windows::{BAR, Window};
use crate::world_link::{WorldCommand, WorldUpdate};
use crate::zone_map::ZoneMap;
use hakurei_login::Session;

use gpui::{
    Context, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, StatefulInteractiveElement, Styled, prelude::FluentBuilder,
};
use hakurei_client::world::{Feature, IncidentView};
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

/// A French keyboard writes these where others have the digits.
fn digit(key: &str) -> &str {
    const DIGITS: [(&str, &str); 9] = [
        ("&", "1"),
        ("é", "2"),
        ("\"", "3"),
        ("'", "4"),
        ("(", "5"),
        ("-", "6"),
        ("è", "7"),
        ("_", "8"),
        ("ç", "9"),
    ];
    let found = DIGITS.iter().find(|(written, _)| *written == key);
    found.map_or(key, |(_, digit)| digit)
}

/// The step an arrow key stands for. The sides of the cells run down to the right
/// and down to the left.
pub fn arrow(key: &str) -> Option<(i32, i32)> {
    match key {
        "right" => Some((1, 0)),
        "left" => Some((-1, 0)),
        "down" => Some((0, 1)),
        "up" => Some((0, -1)),
        _ => None,
    }
}

/// What the chat tells the player when features go off or come back.
fn switched(before: &[Feature], after: &[Feature]) -> Vec<String> {
    let news = |text: &str, these: &[Feature], those: &[Feature]| {
        let new = these.iter().filter(|feature| !those.contains(feature));
        let new: Vec<_> = new.map(|feature| feature.title()).collect();
        (!new.is_empty()).then(|| format!("{text}: {}.", new.join(", ")))
    };
    let off = news("Switched off for now", after, before);
    let on = news("Back again", before, after);
    off.into_iter().chain(on).collect()
}

/// What the player hears when an incident begins or is over.
fn incident_news(before: &IncidentView, now: &IncidentView) -> Option<String> {
    let known = incident::current(now)?;
    let same = before.incident == now.incident;
    match (same, incident::is_over(before), incident::is_over(now)) {
        (true, false, true) => Some(format!("{} is over. {}", known.name, known.over)),
        (false, _, false) => Some(format!("{}. {}", known.name, known.about)),
        _ => None,
    }
}

/// Whether a key does what the place of the player is for. It must not start a
/// duel or give offerings behind an open window.
fn acts(key: &str, window: Option<Window>) -> bool {
    key == "f" && window.is_none()
}

/// Who else is in the duel that the player declares a deck for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Company {
    /// Nobody yet, though the player's group may come.
    Own,
    /// Whoever started this battle, on the same side or on the other.
    Host(u64),
    /// This player, whom the server asks to spar.
    Rival(u64),
    /// Whoever else looks for a ranked duel.
    Anybody,
}

/// What lies over a screen and takes the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Window(Window),
    Dialogue,
}

/// Whether a key writes something: such a key alone may be pressed by mistake,
/// or by speech, so the player can switch it off as a shortcut.
fn writes(key: &str) -> bool {
    key.chars().count() == 1
}

/// Root view: holds the per-screen views and moves between them. main.rs feeds
/// it what the other views and the network tasks report.
pub struct Shell {
    pub screen: Screen,
    /// The window over the world or the battle.
    pub window: Option<Window>,
    /// Keys the player presses go here, unless they are typing somewhere.
    pub focus: FocusHandle,
    /// The open window or the dialogue, which keeps the focus to itself.
    pub over: FocusHandle,
    /// What was open at the last frame, to see when it changes.
    pub was_over: Option<Over>,
    pub config: AppConfig,
    /// Whether there is a sign-in to end.
    pub signed_in: bool,
    pub prelude_view: gpui::Entity<Prelude>,
    pub zone_view: gpui::Entity<ZoneMap>,
    /// The goal in the world, and the dialogue over any screen.
    pub story_view: gpui::Entity<StoryView>,
    pub chat_view: gpui::Entity<Chat>,
    pub group_view: gpui::Entity<GroupPanel>,
    pub friends_view: gpui::Entity<FriendsWindow>,
    pub guild_view: gpui::Entity<GuildWindow>,
    pub bag_view: gpui::Entity<BagWindow>,
    pub market_view: gpui::Entity<MarketWindow>,
    pub newspaper_view: gpui::Entity<NewspaperWindow>,
    pub contest_view: gpui::Entity<ContestWindow>,
    pub ranking_view: gpui::Entity<RankingWindow>,
    pub report_view: gpui::Entity<ReportWindow>,
    /// Who leads which contested region this week.
    /// What happens to all of Gensokyo this week.
    pub incident: IncidentView,
    pub leaders: Vec<(&'static str, &'static hakurei_content::Side)>,
    /// What the server has switched off for this player.
    pub off: Vec<Feature>,
    /// The server has other content packs than this program.
    pub other_content: bool,
    /// The player whose menu is open.
    pub picked: Option<Picked>,
    /// The player has pressed "Block" in that menu once.
    pub sure_block: bool,
    /// With whom the player declares their deck for a duel.
    pub company: Company,
    pub social_tx: mpsc::UnboundedSender<SocialCommand>,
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
    pub xp: u64,
    /// The scenario of the encounter the player challenges.
    pub scenario: &'static str,
    /// Why the server refused the last deck.
    pub join_error: Option<String>,
    /// The server does not answer.
    pub offline: bool,
    pub giving_up: GivingUp,
    /// Connects to the overworld. Taken once the player is signed in.
    pub enter_world: Option<Box<dyn FnOnce(Option<Session>)>>,
    pub session_store: std::sync::Arc<dyn hakurei_login::session_store::SessionStore>,
    pub world_tx: mpsc::UnboundedSender<WorldCommand>,
    pub join_tx: mpsc::UnboundedSender<Join>,
    pub cmd_tx: mpsc::UnboundedSender<Command>,
}

impl Shell {
    pub fn sign_in_ended(&mut self, outcome: Result<Session, String>, _: &mut Context<Self>) {
        match outcome {
            Ok(session) => {
                self.login_error = None;
                self.signed_in = true;
                hakurei_login::session_store::persist(&*self.session_store, &session);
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
        self.set_character(class, cx);
        self.screen = Screen::World;
    }

    pub fn set_character(&mut self, class: u32, cx: &mut Context<Self>) {
        self.class = class;
        self.zone_view.update(cx, |z, _| z.set_character(class));
    }

    /// Keep the decks for the next launch.
    pub fn remember_decks(&mut self, cx: &mut Context<Self>) {
        let decks = self.deck_view.read(cx).decks();
        if self.config.decks != *decks {
            self.config.decks = decks.clone();
            crate::config::save(&self.config);
        }
    }

    pub fn set_full_screen(&mut self, full: bool, window: &gpui::Window) {
        if window.is_fullscreen() != full {
            window.toggle_fullscreen();
        }
        self.config.full_screen = full;
        crate::config::save(&self.config);
    }

    /// What takes the focus over the screen now.
    fn over(&self, cx: &gpui::App) -> Option<Over> {
        match self.story_view.read(cx).speaking() {
            true => Some(Over::Dialogue),
            false => self.window.map(Over::Window),
        }
    }

    /// Go to the next thing to press, and not past the end of an open window.
    fn move_focus(&mut self, back: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        match back {
            true => window.focus_prev(cx),
            false => window.focus_next(cx),
        }
        if self.over(cx).is_some() && !self.over.contains_focused(window, cx) {
            window.focus(&self.over, cx);
        }
        cx.notify();
    }

    /// Say what a player who does not see the screen has to know. The focused
    /// element has it as its name, which a screen reader says when it changes.
    fn spoken(&self, cx: &gpui::App) -> String {
        match self.screen {
            Screen::World => self.zone_view.read(cx).spoken(cx),
            Screen::Battle => self.battle_view.read(cx).spoken(),
            Screen::Deck => "Declare your spell cards".into(),
            _ => "Hakurei".into(),
        }
    }

    fn key_pressed(
        &mut self,
        event: &KeyDownEvent,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let held = event.keystroke.modifiers;
        if held.control || held.alt || held.platform {
            return;
        }
        let key = digit(&event.keystroke.key);
        if key == "tab" {
            self.move_focus(held.shift, window, cx);
            cx.stop_propagation();
            return;
        }
        // Whoever types into a field has the keys.
        let mut contexts = window.context_stack().into_iter();
        if contexts.any(|context| context.contains(crate::text_input::CONTEXT)) {
            return;
        }
        // The button that has the focus is pressed when the key goes up.
        let on_button = !self.focus.is_focused(window) && !self.over.is_focused(window);
        if on_button && matches!(key, "space" | "enter") {
            return;
        }
        if !self.config.letter_keys && writes(key) {
            return;
        }
        if self.story_view.read(cx).speaking() {
            if matches!(key, "space" | "enter") {
                self.story_view.update(cx, |story, cx| story.go_on(cx));
            }
            return;
        }
        if key == "escape" && self.picked.take().is_some() {
            cx.notify();
            return;
        }
        if key == "escape" && self.window.is_some() {
            self.close_window(cx);
            return;
        }
        let pages = match key {
            "pagedown" => Some(0.8),
            "pageup" => Some(-0.8),
            "down" => Some(0.1),
            "up" => Some(-0.1),
            _ => None,
        };
        let walks = matches!(self.screen, Screen::World | Screen::Battle) && self.window.is_none();
        if let Some(pages) = pages.filter(|_| !walks) {
            theme::scroll_by(pages);
            cx.notify();
            return;
        }
        let used = match self.screen {
            Screen::Prelude if matches!(key, "space" | "enter") => {
                self.prelude_read((), cx);
                cx.notify();
                true
            }
            // Space must not end the turn behind an open window.
            Screen::Battle if self.window.is_none() => {
                self.battle_view.update(cx, |b, cx| b.key(key, cx))
            }
            Screen::World if self.window == Some(Window::Cards) => {
                self.deck_view.update(cx, |d, cx| d.key(key, cx))
            }
            Screen::World if self.window.is_none() && arrow(key).is_some() => {
                let step = arrow(key).unwrap_or_default();
                self.zone_view.update(cx, |z, cx| z.step(step, cx));
                true
            }
            Screen::World if acts(key, self.window) => {
                self.zone_view.update(cx, |z, cx| z.act(cx));
                true
            }
            Screen::Deck if key == "escape" => {
                self.leave_deck(cx);
                true
            }
            Screen::Deck => self.deck_view.update(cx, |d, cx| d.key(key, cx)),
            _ => false,
        };
        if used {
            return;
        }
        if key == "enter" && matches!(self.screen, Screen::World | Screen::Battle) {
            let chat = self.chat_view.focus_handle(cx);
            window.focus(&chat, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let window = match key {
            "n" => Some(Window::Newspaper),
            "v" => Some(Window::Contests),
            "r" => Some(Window::Ranking),
            _ => BAR.iter().find(|e| e.key == key).map(|e| e.window),
        };
        if let Some(window) = window.filter(|window| self.can_open(*window, cx)) {
            self.toggle_window(window, cx);
        }
    }

    /// Whether a feature is on, as far as this client knows.
    pub fn has(&self, feature: Feature) -> bool {
        !self.off.contains(&feature)
    }

    fn features_changed(&mut self, off: Vec<Feature>, cx: &mut Context<Self>) {
        if off == self.off {
            return;
        }
        let news = switched(&self.off, &off);
        self.off = off;
        let story = self.has(Feature::Story);
        let packs = self.has(Feature::ContentPacks);
        self.story_view
            .update(cx, |s, cx| s.set_on(story, packs, cx));
        let goal = self.story_view.read(cx).goal();
        let walking = self.has(Feature::Walking);
        let donations = self.has(Feature::Donations);
        let errands = self.has(Feature::Errands);
        self.zone_view.update(cx, |z, _| {
            z.set_goal(goal);
            z.walking_on = walking;
            z.donations_on = donations;
            z.errands.off = !errands;
        });
        let points = self.has(Feature::SpellPoints);
        self.deck_view.update(cx, |d, _| d.points_on = points);
        let trading = self.has(Feature::Trading);
        let crafting = self.has(Feature::Crafting);
        let helps = self.bag_view.update(cx, |bag, _| {
            bag.trading_on = trading;
            bag.crafting_on = crafting;
            bag.helps()
        });
        self.deck_view.update(cx, |d, _| d.set_helps(helps));
        let market = self.has(Feature::Market);
        self.market_view.update(cx, |m, _| m.market_on = market);
        self.decorate(cx);
        if self.window.is_some_and(|window| !self.offers(window, cx)) {
            self.close_window(cx);
        }
        self.chat_view.update(cx, |chat, cx| {
            for text in news {
                chat.note(text, cx);
            }
        });
    }

    /// Show the sky of the incident and who leads the contested regions, and open the markets of their
    /// festivals.
    fn decorate(&mut self, cx: &mut Context<Self>) {
        let happens = self.has(Feature::SharedIncidents);
        let sky = incident::current(&self.incident);
        let sky = sky.filter(|_| happens && !incident::is_over(&self.incident));
        crate::diorama::set_sky(sky);
        let feast = happens && incident::is_invited(&self.incident);
        self.zone_view.update(cx, |zone, cx| {
            zone.feast_on = feast;
            cx.notify();
        });
        let on = self.has(Feature::FactionContests);
        let leaders = if on { self.leaders.clone() } else { Vec::new() };
        crate::zone_art::set_leaders(leaders.clone());
        self.market_view.update(cx, |market, cx| {
            market.set_festivals(leaders.into_iter().map(|(zone, _)| zone).collect(), cx);
        });
    }

    /// Tell the player once when the server has other packs than this program.
    fn compare_content(&mut self, version: &str, cx: &mut Context<Self>) {
        // An older server does not say.
        let other = !version.is_empty() && version != hakurei_content::catalog().version();
        if other && !self.other_content {
            let text = "The server has other content than your game. Restart the game \
                        to update it, or duels and story may look wrong.";
            self.chat_view.update(cx, |chat, cx| chat.note(text, cx));
        }
        self.other_content = other;
    }

    /// Whether a window makes sense on this screen.
    fn can_open(&self, window: Window, cx: &gpui::App) -> bool {
        if !self.offers(window, cx) {
            return false;
        }
        match self.screen {
            Screen::World => true,
            // The deck and the way there can't change now.
            Screen::Battle => matches!(window, Window::Help | Window::Menu),
            _ => window == Window::Menu,
        }
    }

    fn leave_deck(&mut self, cx: &mut Context<Self>) {
        self.remember_decks(cx);
        self.screen = Screen::World;
        cx.notify();
    }

    pub fn world_changed(&mut self, update: WorldUpdate, cx: &mut Context<Self>) {
        let mut unfinished = None;
        match &update {
            WorldUpdate::Sheet(sheet) => {
                let gained = sheet.xp.saturating_sub(self.xp);
                if gained > 0 {
                    let _ = self.social_tx.send(SocialCommand::ReadBag);
                    if self.has(Feature::FactionContests) {
                        let _ = self.social_tx.send(SocialCommand::ReadContests);
                    }
                    if self.has(Feature::SharedIncidents) {
                        let _ = self.social_tx.send(SocialCommand::ReadIncident);
                    }
                }
                if self.screen == Screen::Battle && gained > 0 {
                    let level = (sheet.level > self.level).then_some(sheet.level);
                    self.battle_view
                        .update(cx, |b, _| b.set_reward(gained, level));
                }
                let (class, level) = (self.class, sheet.level);
                self.deck_view.update(cx, |d, _| {
                    d.set_points(sheet.spell_points.clone());
                    d.set_class(class, level);
                });
                self.level = level;
                self.xp = sheet.xp;
            }
            WorldUpdate::Off(off) => self.features_changed(off.clone(), cx),
            WorldUpdate::Content(version) => self.compare_content(version, cx),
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
            let zone = hakurei_content::find_zone(&at.zone_id).map(|zone| zone.id);
            self.bag_view.update(cx, |bag, cx| bag.set_zone(zone, cx));
            self.market_view
                .update(cx, |market, cx| market.set_zone(zone, cx));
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
        self.close_window(cx);
        self.picked = None;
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
    pub fn give_up(&mut self, cx: &mut Context<Self>) {
        if self.giving_up == GivingUp::No {
            self.giving_up = GivingUp::Asked;
        } else {
            let _ = self.world_tx.send(WorldCommand::GiveUp);
            self.window = None;
            self.battle_left((), cx);
            self.giving_up = GivingUp::Sent;
        }
        cx.notify();
    }

    pub fn social_changed(&mut self, update: SocialUpdate, cx: &mut Context<Self>) {
        if let SocialUpdate::Me(me) = &update {
            let number = me.number;
            self.battle_view.update(cx, |b, _| b.set_me(number));
        }
        let mut news = self.friends_view.update(cx, |friends, cx| {
            cx.notify();
            friends.apply(&update)
        });
        news.extend(self.guild_view.update(cx, |guild, cx| {
            cx.notify();
            guild.apply(&update)
        }));
        let trading = self.bag_view.read(cx).is_trading();
        news.extend(self.bag_view.update(cx, |bag, cx| {
            cx.notify();
            bag.apply(&update)
        }));
        self.market_view.update(cx, |market, cx| {
            cx.notify();
            market.apply(&update, cx);
        });
        if matches!(update, SocialUpdate::Bag(_)) {
            let helps = self.bag_view.read(cx).helps();
            self.deck_view.update(cx, |deck, _| deck.set_helps(helps));
        }
        self.contest_view.update(cx, |contests, cx| {
            cx.notify();
            contests.apply(&update);
        });
        news.extend(self.ranking_view.update(cx, |ranking, cx| {
            cx.notify();
            ranking.apply(&update)
        }));
        if let SocialUpdate::Contests(contests) = &update {
            self.leaders = leaders(contests).collect();
            self.decorate(cx);
        }
        if let SocialUpdate::Incident(view) | SocialUpdate::Feasted(view) = &update {
            let was = std::mem::replace(&mut self.incident, view.clone());
            news.extend(incident_news(&was, view));
            self.decorate(cx);
        }
        if let SocialUpdate::Bag(bag) = &update {
            self.zone_view
                .update(cx, |zone, _| zone.errands.set_bag(bag));
        }
        if let SocialUpdate::Errands(errands) = &update {
            news.extend(self.zone_view.update(cx, |zone, cx| {
                cx.notify();
                zone.errands.set(errands)
            }));
        }
        self.newspaper_view.update(cx, |paper, cx| {
            cx.notify();
            paper.apply(&update);
        });
        if let SocialUpdate::Newspaper(paper) = &update
            && paper.latest > self.config.issue
        {
            self.config.issue = paper.latest;
            crate::config::save(&self.config);
            if self.window != Some(Window::Newspaper) {
                news.push("A new issue of the newspaper is out. Press N to read it.".into());
            }
        }
        // Both see at once that the trade begins.
        let begins = !trading && self.bag_view.read(cx).is_trading();
        if begins && self.screen == Screen::World && self.window.is_none() {
            self.toggle_window(Window::Bag, cx);
        }
        news.extend(self.group_view.update(cx, |group, cx| {
            cx.notify();
            group.apply(&update)
        }));
        self.chat_view.update(cx, |chat, cx| {
            chat.apply(update, cx);
            for text in news {
                chat.note(text, cx);
            }
        });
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
        if !self.has(Feature::Duels) {
            let why = "Nobody can start a duel for now.";
            self.zone_view.update(cx, |z, _| z.notify(why.into()));
            return;
        }
        let scenario = match (self.story_view.read(cx).duel_at(place), place.kind) {
            (Some(duel), _) => duel,
            (None, PlaceKind::Encounter { scenario }) => scenario,
            _ => {
                let why = "There is nobody left to fight here.";
                self.zone_view.update(cx, |z, _| z.notify(why.into()));
                return;
            }
        };
        self.company = Company::Own;
        self.declare_for(scenario, self.class, cx);
    }

    /// The player answers a friend who waits for them in a battle.
    pub fn join_friend(&mut self, joining: Joining, cx: &mut Context<Self>) {
        if self.screen != Screen::World {
            return;
        }
        if joining.spar {
            let text = format!(
                "You fight {} for practice. Nobody loses anything.",
                joining.name
            );
            return self.declare_against(Company::Host(joining.battle.battle_id), text, cx);
        }
        let far = joining
            .cell
            .filter(|cell| !self.zone_view.read(cx).sees(*cell));
        if let Some(cell) = far {
            let why = format!("{} is far away. Join when you are there.", joining.name);
            self.zone_view.update(cx, |z, _| {
                z.walk_up_to(cell);
                z.notify(why);
            });
            return;
        }
        let scenario = hakurei_content::find_scenario(&joining.battle.scenario).name;
        self.company = Company::Host(joining.battle.battle_id);
        self.declare_for(scenario, joining.battle.class, cx);
    }

    /// Ask another player for a duel, once the player has declared a deck.
    pub fn spar(&mut self, number: u64, name: &str, cx: &mut Context<Self>) {
        let text = format!("You ask {name} for a duel. Nobody loses anything.");
        self.declare_against(Company::Rival(number), text, cx);
    }

    /// Look for a ranked duel, once the player has declared a deck.
    pub fn look_for_duel(&mut self, (): (), cx: &mut Context<Self>) {
        if self.screen != Screen::World || !self.has(Feature::RankedDuels) {
            return;
        }
        self.company = Company::Anybody;
        self.declare_for(hakurei_content::SPARRING, self.class, cx);
        let text = "You meet whoever else looks for a ranked duel, or wait up to three minutes.";
        self.deck_view
            .update(cx, |deck, _| deck.set_ranked(text.into()));
    }

    fn declare_against(&mut self, company: Company, text: String, cx: &mut Context<Self>) {
        self.company = company;
        self.declare_for(hakurei_content::SPARRING, self.class, cx);
        self.deck_view.update(cx, |deck, _| deck.set_rival(text));
    }

    /// The player finished a battle and challenges whoever is there now: a duel
    /// of the story is fought only until it is won.
    pub fn fight_again(&mut self, (): (), cx: &mut Context<Self>) {
        self.battle_left((), cx);
        if let Some(place) = self.story_view.read(cx).place() {
            self.challenged(place, cx);
        }
    }

    fn declare_for(&mut self, scenario: &'static str, class: u32, cx: &mut Context<Self>) {
        self.scenario = scenario;
        self.join_error = None;
        self.close_window(cx);
        self.picked = None;
        let level = self.level;
        self.deck_view.update(cx, |d, _| {
            d.set_class(class, level);
            d.set_scenario(Some(scenario));
        });
        self.screen = Screen::Deck;
    }

    pub fn deck_declared(&mut self, choice: DeckChoice, cx: &mut Context<Self>) {
        self.remember_decks(cx);
        let join = JoinRequest {
            class: choice.class,
            declared_cards: choice.declared_cards,
            spell_points: choice.spell_points,
            friend: match self.company {
                Company::Host(battle) => Some(battle),
                _ => None,
            },
            spar_with: match self.company {
                Company::Rival(number) => Some(number),
                _ => None,
            },
            ranked: self.company == Company::Anybody,
            item: choice.item.map_or(String::new(), |item| item.id.into()),
        };
        if join.ranked {
            self.ranking_view.update(cx, |ranking, _| ranking.begin());
        }
        self.enter_battle(self.scenario, Join::New(join), cx);
        // A duel with others is not the player's own story.
        if self.company == Company::Own && self.story_view.update(cx, |s, cx| s.open_duel(cx)) {
            // The story has its own dialogue for this duel.
            self.battle_view.update(cx, |b, _| b.intro = None);
        }
    }

    pub fn battle_changed(&mut self, update: ProjectionUpdate, cx: &mut Context<Self>) {
        match update {
            // Nobody came. The one who asked reads why.
            ProjectionUpdate::Snapshot(world) if world.called_off => {
                let rival = self.battle_view.read(cx).asking().map(String::from);
                let looked = self.battle_view.read(cx).looking();
                self.battle_left((), cx);
                if let Some(name) = rival {
                    let why = format!("{name} does not want to spar now.");
                    self.zone_view.update(cx, |z, _| z.notify(why));
                }
                if looked {
                    let why = "Nobody else looks for a ranked duel now.";
                    self.zone_view.update(cx, |z, _| z.notify(why.into()));
                }
            }
            ProjectionUpdate::Snapshot(world) => {
                self.story_view
                    .update(cx, |s, cx| s.battle_changed(&world, cx));
                let ended = self.battle_view.update(cx, |b, cx| {
                    let running = b.running();
                    b.set_world(world);
                    cx.notify();
                    running && !b.running()
                });
                if ended {
                    // How much XP it brought.
                    let _ = self.world_tx.send(WorldCommand::Return);
                    if self.battle_view.read(cx).ranked() {
                        self.ranking_view.update(cx, |ranking, _| ranking.finish());
                        let _ = self.social_tx.send(SocialCommand::ReadRanking);
                    }
                    self.close_window(cx);
                }
            }
            // An item that came along is gone from the bag.
            ProjectionUpdate::Joined(_) => {
                let _ = self.social_tx.send(SocialCommand::ReadBag);
            }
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
    pub fn battle_left(&mut self, (): (), cx: &mut Context<Self>) {
        self.giving_up = GivingUp::No;
        let battle = self.battle_view.read(cx);
        if battle.asking().is_some() || battle.looking() {
            // The server frees the player once nobody is asked any more.
            let _ = self.world_tx.send(WorldCommand::GiveUp);
            self.giving_up = GivingUp::Sent;
        }
        let _ = self.cmd_tx.send(Command::Leave);
        let _ = self.world_tx.send(WorldCommand::Return);
        self.screen = Screen::World;
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::art::set_scale(window.scale_factor());
        window.set_rem_size(gpui::px(self.config.text_size.rem()));
        theme::set_rem(self.config.text_size.rem());
        theme::set_room(window.viewport_size().width.into());
        cx.set_reduce_motion(self.config.less_motion);
        crate::diorama::set_still(self.config.less_motion);
        let evening = matches!(
            window.appearance(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
        );
        if theme::set_dark(self.config.look.is_dark(evening)) {
            crate::diorama::forget();
            crate::zone_art::forget();
            crate::ground::forget();
            self.zone_view.update(cx, |zone, _| zone.relight());
            cx.refresh_windows();
        }
        let over = self.over(cx);
        if over != self.was_over {
            self.was_over = over;
            theme::set_over(over.is_some());
            let to = if over.is_some() {
                &self.over
            } else {
                &self.focus
            };
            window.focus(to, cx);
        } else if window.focused(cx).is_none() {
            // The button that had it is gone.
            let to = if over.is_some() {
                &self.over
            } else {
                &self.focus
            };
            window.focus(to, cx);
        }
        let spoken = self.spoken(cx);
        let fighting = self.screen == Screen::Battle;
        self.chat_view
            .update(cx, |chat, _| chat.set_small(fighting));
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
                        .text_color(gpui::rgb(theme::foe()))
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
            Screen::World => {
                let (map, errands) = self
                    .zone_view
                    .update(cx, |zone, cx| (zone.small_map(cx), zone.errand_panel(cx)));
                gpui::div()
                    .size_full()
                    .relative()
                    // The land goes on past the edge of the screen.
                    .overflow_hidden()
                    .child(self.zone_view.clone())
                    .child(
                        gpui::div()
                            .absolute()
                            .top_4()
                            .left_4()
                            .w(theme::u(226.0))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(self.player_frame(cx))
                            .child(self.group_view.clone()),
                    )
                    .child(
                        gpui::div()
                            .absolute()
                            .top_4()
                            .right_4()
                            .w(theme::u(306.0))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(map)
                            .children(goal_panel(self.story_view.read(cx)))
                            .children(
                                self.has(Feature::SharedIncidents)
                                    .then(|| incident::panel(&self.incident))
                                    .flatten(),
                            )
                            .children(errands),
                    )
                    .child(
                        gpui::div()
                            .absolute()
                            .left_4()
                            .map(|s| match theme::is_large() {
                                true => s.bottom(theme::u(70.0)),
                                false => s.bottom_4(),
                            })
                            .child(self.chat_view.clone()),
                    )
                    .child(self.menu_bar(cx))
                    .into_any_element()
            }
            Screen::Deck => gpui::div()
                .size_full()
                .relative()
                .child(self.deck_view.clone())
                .child(
                    theme::secondary("deck-back", "Back to the world")
                        .absolute()
                        .top_4()
                        .left_4()
                        .on_click(cx.listener(|shell, _, _, cx| shell.leave_deck(cx))),
                )
                .children(self.join_error.as_ref().map(|why| {
                    gpui::div()
                        .absolute()
                        .bottom_4()
                        .left_0()
                        .right_0()
                        .text_center()
                        .text_color(gpui::rgb(theme::foe()))
                        .child(format!("The battle did not start: {why}"))
                }))
                .into_any_element(),
            Screen::Battle => gpui::div()
                .size_full()
                .relative()
                .child(self.battle_view.clone())
                // Large text has no room beside a dialogue.
                .children(
                    (!theme::is_large() || !self.battle_view.read(cx).asks()).then(|| {
                        // Above the hand of cards.
                        gpui::div()
                            .absolute()
                            .left_4()
                            .bottom(theme::u(170.0))
                            .child(self.chat_view.clone())
                    }),
                )
                .child(
                    theme::secondary("battle-menu", "Menu")
                        .occlude()
                        .absolute()
                        .top_4()
                        .left_4()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(theme::keycap("Esc"))
                        .on_click(
                            cx.listener(|shell, _, _, cx| shell.toggle_window(Window::Menu, cx)),
                        ),
                )
                .into_any_element(),
            Screen::Prelude => gpui::div()
                .size_full()
                .child(self.prelude_view.clone())
                .into_any_element(),
        };
        gpui::div()
            .id("shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|shell, event, window, cx| {
                shell.key_pressed(event, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .font_family(theme::BODY)
            .role(gpui::Role::Application)
            .aria_label(spoken)
            .bg(gpui::rgb(theme::page()))
            .text_color(gpui::rgb(theme::ink()))
            .child(body)
            .children(self.open_window(window.viewport_size(), cx))
            .children(self.player_menu(cx))
            .child(match over {
                Some(Over::Dialogue) => gpui::div()
                    .id("dialogue")
                    .absolute()
                    .inset_0()
                    .track_focus(&self.over)
                    .tab_index(0)
                    .role(gpui::Role::Dialog)
                    .aria_label(self.story_view.read(cx).spoken())
                    .child(self.story_view.clone())
                    .into_any_element(),
                _ => self.story_view.clone().into_any_element(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digit_row_works_on_a_french_keyboard() {
        assert_eq!(digit("&"), "1");
        assert_eq!(digit("ç"), "9");
        assert_eq!(digit("3"), "3");
        assert_eq!(digit("escape"), "escape");
    }

    #[test]
    fn the_player_hears_what_is_switched() {
        use Feature::{Chat, SharedDuels, Trading};
        let off = switched(&[], &[Chat, SharedDuels]);
        assert_eq!(off, ["Switched off for now: chat, shared duels."]);
        assert_eq!(
            switched(&[Chat, SharedDuels], &[Chat, Trading]),
            [
                "Switched off for now: trading.",
                "Back again: shared duels."
            ]
        );
    }

    #[test]
    fn an_incident_is_told_when_it_begins_and_ends() {
        let at = |won| IncidentView {
            incident: "scarlet_mist".into(),
            won,
            goal: 30,
            ..Default::default()
        };
        let quiet = IncidentView::default();
        assert!(incident_news(&quiet, &at(3)).is_some());
        assert_eq!(incident_news(&at(3), &at(4)), None);
        let over = incident_news(&at(29), &at(30)).unwrap();
        assert!(over.starts_with("The scarlet mist is over."), "{over}");
        assert_eq!(incident_news(&at(30), &at(31)), None);
        assert_eq!(incident_news(&quiet, &at(30)), None, "old news");
        assert_eq!(incident_news(&at(30), &quiet), None);
    }

    #[test]
    fn nothing_happens_behind_an_open_window() {
        assert!(acts("f", None));
        assert!(!acts("v", None));
        for window in [Window::Contests, Window::Map, Window::Bag] {
            assert!(!acts("f", Some(window)), "{window:?}");
        }
    }
}
