//! The story in the client: the goal on the world screen, and the dialogue
//! box over whatever screen is showing. The text is content; the server says
//! how far the player is.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, div, img, px, rgb, rgba,
};
use hakurei_client::world::story_service_client::StoryServiceClient;
use hakurei_client::world::{FinishTalkRequest, GetStoryRequest};
use hakurei_content::story::{
    DRAWN, LOST, Line, Objective, Step, current_step, find_step, story_fight,
};
use hakurei_content::{Place, catalog};
use hakurei_core::world::Coord;
use tokio::sync::mpsc;

use crate::net::{ProjectionWorld, TokenSlot, auth_interceptor};
use crate::{art, theme};

/// Pause before asking a server again that did not answer.
const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

/// What the story wants the player to do where they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoryAction {
    Talk,
    Duel,
}

#[derive(Clone, Copy)]
pub enum StoryCommand {
    /// Ask how far the player is, because a duel may have moved the story.
    Refresh,
    /// The player heard this step out.
    FinishTalk(&'static str),
}

/// Dialogue on screen, one line at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Scene {
    lines: &'static [Line],
    at: usize,
    /// The talk that this scene finishes.
    finishes: Option<&'static str>,
}

impl Scene {
    fn new(lines: &'static [Line]) -> Self {
        Self {
            lines,
            at: 0,
            finishes: None,
        }
    }
}

/// What the player knows of the story, without any interface.
#[derive(Default)]
struct Story {
    /// The last finished step, once the server has answered.
    finished: Option<Option<String>>,
    /// Switched off by the server. The duels that run still end like before.
    off: bool,
    /// The parts of the story from content packs are switched off.
    packs_off: bool,
    /// The place the player can use.
    place: Option<&'static Place>,
    scene: Option<Scene>,
    /// The scenario of the story duel being played.
    duel: Option<&'static str>,
}

impl Story {
    /// Whether the server does not tell the current step now.
    fn rests(&self) -> bool {
        let step = self
            .finished
            .as_ref()
            .and_then(|f| current_step(f.as_deref()));
        self.off || self.packs_off && step.is_some_and(|s| catalog().is_packed(s.id))
    }

    fn step(&self) -> Option<&'static Step> {
        if self.rests() {
            return None;
        }
        current_step(self.finished.as_ref()?.as_deref())
    }

    /// Whether the player is where the current step takes place.
    fn at_step(&self) -> bool {
        self.step()
            .is_some_and(|s| Some(s.place) == self.place.map(|p| p.id))
    }

    /// The server's answer. A step that was just won has something more to say.
    fn progress(&mut self, finished: Option<String>) {
        let before = self.finished.replace(finished.clone());
        if before.is_none() || before == Some(finished.clone()) {
            return;
        }
        let after = finished.as_deref().and_then(find_step).map(|s| s.after);
        if let Some(lines) = after.filter(|lines| !lines.is_empty()) {
            self.scene = Some(Scene::new(lines));
        }
    }

    /// Open the talk of the current step, if the player is there.
    fn open_talk(&mut self) {
        if let Some(step) = self.step()
            && self.at_step()
            && step.objective == Objective::Talk
        {
            self.scene = Some(Scene {
                finishes: Some(step.id),
                ..Scene::new(step.lines)
            });
        }
    }

    /// Go back to a battle that already began. Returns the scenario of the
    /// current step, if its duel is fought where the player is.
    fn resume_duel(&mut self) -> Option<&'static str> {
        self.duel = self
            .finished
            .as_ref()
            .zip(self.place)
            .and_then(|(finished, place)| story_fight(finished.as_deref(), place.id));
        self.duel
    }

    /// Start that duel, with the dialogue before it.
    fn open_duel(&mut self) -> Option<&'static str> {
        if self.rests() {
            self.duel = None;
            return None;
        }
        let duel = self.resume_duel();
        if duel.is_some() {
            self.scene = self.step().map(|s| Scene::new(s.lines));
        }
        duel
    }

    /// The battle ended. A win is told by the progress that follows it.
    fn battle_over(&mut self, won: bool, drawn: bool) {
        if self.duel.is_some() && !self.duel_is_won() && !won {
            self.scene = Some(Scene::new(if drawn { DRAWN } else { LOST }));
        }
    }

    /// Whether the duel on screen has already moved the story on, so that
    /// playing it again is only for fun.
    fn duel_is_won(&self) -> bool {
        self.step().map(|s| s.objective) != self.duel.map(Objective::Win)
    }

    /// Show the next line, or close the scene. Returns the talk this finished.
    fn next(&mut self) -> Option<&'static str> {
        let scene = self.scene.as_mut()?;
        scene.at += 1;
        if scene.at < scene.lines.len() {
            return None;
        }
        self.close()
    }

    fn close(&mut self) -> Option<&'static str> {
        self.scene.take().and_then(|s| s.finishes)
    }
}

pub struct StoryView {
    story: Story,
    /// The battle on screen has ended and was counted.
    over: bool,
    cmd_tx: mpsc::UnboundedSender<StoryCommand>,
}

impl StoryView {
    pub fn new(cmd_tx: mpsc::UnboundedSender<StoryCommand>) -> Self {
        Self {
            story: Story::default(),
            over: false,
            cmd_tx,
        }
    }

    pub fn progress(&mut self, finished: Option<String>, cx: &mut Context<Self>) {
        self.story.progress(finished);
        cx.notify();
    }

    /// Whether the server tells the story, and the parts of it from packs.
    pub fn set_on(&mut self, on: bool, packs: bool, cx: &mut Context<Self>) {
        self.story.off = !on;
        self.story.packs_off = !packs;
        cx.notify();
    }

    /// The player now stands at `place`, or at none.
    pub fn moved_to(&mut self, place: Option<&'static Place>, cx: &mut Context<Self>) {
        self.story.place = place;
        cx.notify();
    }

    /// The place the player stands at.
    pub fn place(&self) -> Option<&'static Place> {
        self.story.place
    }

    /// What the player can do for the story at the place where they stand.
    pub fn action(&self) -> Option<StoryAction> {
        let step = self.story.step().filter(|_| self.story.at_step())?;
        Some(match step.objective {
            Objective::Talk => StoryAction::Talk,
            Objective::Win(_) => StoryAction::Duel,
        })
    }

    pub fn open_talk(&mut self, cx: &mut Context<Self>) {
        self.story.open_talk();
        cx.notify();
    }

    /// The last finished step, once the server has answered.
    pub fn finished(&self) -> Option<Option<&str>> {
        Some(self.story.finished.as_ref()?.as_deref())
    }

    /// Somebody is speaking.
    pub fn speaking(&self) -> bool {
        self.story.scene.is_some()
    }

    /// The line that is said now, for a screen reader.
    pub fn spoken(&self) -> String {
        let line = self.story.scene.map(|scene| scene.lines[scene.at]);
        line.map_or(String::new(), |line| match line.who {
            "" => line.text.into(),
            who => format!("{who}: {}", line.text),
        })
    }

    /// Go on to the next line.
    pub fn go_on(&mut self, cx: &mut Context<Self>) {
        let talk = self.story.next();
        self.finish(talk, cx);
    }

    /// The cell of the land where the story continues.
    pub fn goal(&self) -> Option<Coord> {
        let (zone, place) = self.story.step()?.at();
        Some(zone.cell(place.pos))
    }

    /// The scenario of the current step, if its duel is fought at `place`.
    pub fn duel_at(&self, place: &Place) -> Option<&'static str> {
        let finished = self
            .story
            .finished
            .as_ref()
            .filter(|_| !self.story.rests())?;
        story_fight(finished.as_deref(), place.id)
    }

    /// A battle starts. Returns whether it is the duel of the current step.
    pub fn open_duel(&mut self, cx: &mut Context<Self>) -> bool {
        self.over = false;
        cx.notify();
        self.story.open_duel().is_some()
    }

    /// The player returns to a battle that already began. Returns the scenario
    /// of the current step, if this is its duel.
    pub fn resume_duel(&mut self) -> Option<&'static str> {
        self.over = false;
        self.story.resume_duel()
    }

    pub fn battle_changed(&mut self, world: &ProjectionWorld, cx: &mut Context<Self>) {
        if world.sparring {
            return;
        }
        // Sudden death can leave nobody standing, and then nobody wins.
        let drawn = world.entities.iter().all(|e| !e.alive);
        let over = world.winner.is_some() || drawn;
        if over == self.over {
            return;
        }
        self.over = over;
        if over {
            let won = world
                .winner
                .is_some_and(hakurei_core::world::character::is_player_faction);
            self.story.battle_over(won, drawn);
            let _ = self.cmd_tx.send(StoryCommand::Refresh);
        }
        cx.notify();
    }

    fn finish(&mut self, talk: Option<&'static str>, cx: &mut Context<Self>) {
        if let Some(step) = talk {
            let _ = self.cmd_tx.send(StoryCommand::FinishTalk(step));
        }
        cx.notify();
    }
}

/// The figure of whoever speaks. "The other Cirno" looks like Cirno.
fn portrait(who: &str) -> Option<AnyElement> {
    const HEIGHT: f32 = 300.0;
    let name = who.split(' ').next_back()?.to_lowercase();
    let image = art::figure(&name, HEIGHT)?;
    let figure = img(image).w(px(HEIGHT * 0.75)).h(px(HEIGHT));
    Some(figure.into_any_element())
}

/// The dialogue box. Nothing while nobody speaks.
impl Render for StoryView {
    fn render(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(scene) = self.story.scene else {
            return div().into_any_element();
        };
        let line = scene.lines[scene.at];
        let last = scene.at + 1 == scene.lines.len();
        let speaker = div()
            .w(theme::u(225.0))
            .flex_none()
            .children(portrait(line.who));
        let next = theme::primary("story-next", if last { "Close" } else { "Next" });
        let skip = (!last).then(|| {
            theme::secondary("story-skip", "Skip").on_click(cx.listener(|view, _, _, cx| {
                let talk = view.story.close();
                view.finish(talk, cx);
            }))
        });
        let page = format!("{} / {}", scene.at + 1, scene.lines.len());
        div()
            .absolute()
            .inset_0()
            // Clicks belong to the dialogue, not to the board under it.
            .occlude()
            .bg(rgba(theme::page() << 8 | 0x99))
            .flex()
            .items_end()
            .justify_center()
            .pb_8()
            .child(speaker)
            .child(
                theme::panel_of(theme::accent())
                    .flex_1()
                    .max_w(theme::u(700.0))
                    .min_h(theme::u(190.0))
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_3()
                    // Narration has no speaker.
                    .children((!line.who.is_empty()).then(|| {
                        theme::title(line.who)
                            .text_xl()
                            .text_color(rgb(theme::accent()))
                    }))
                    .child(div().flex_1().text_lg().child(theme::words(line.text)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(next.on_click(cx.listener(|view, _, _, cx| view.go_on(cx))))
                            .child(theme::keycap("Space"))
                            .children(skip)
                            .child(div().text_xs().text_color(rgb(theme::soft())).child(page)),
                    ),
            )
            .into_any_element()
    }
}

/// What to do now in the story, under the map of the world screen.
pub fn goal_panel(view: &StoryView) -> Option<AnyElement> {
    if view.story.rests() {
        return None;
    }
    let (title, goal) = match current_step(view.finished()?) {
        Some(step) => (step.chapter().title, step.goal),
        None => (
            "The story rests here",
            "Every zone stays open for duels. The next chapter is still being written.",
        ),
    };
    Some(
        theme::note_of(theme::accent())
            .px_3()
            .py_2()
            .child(theme::title(title).text_color(rgb(theme::accent())))
            .child(div().text_sm().child(theme::words(goal)))
            .into_any_element(),
    )
}

/// Talk to the StoryService on a thread of its own, like the world link.
pub fn spawn(
    addr: String,
    token: TokenSlot,
    mut commands: mpsc::UnboundedReceiver<StoryCommand>,
    progress: mpsc::UnboundedSender<Option<String>>,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("story runtime");
        rt.block_on(async move {
            // Connects with the first request, and again after losing the server.
            let endpoint = match hakurei_client::endpoint(&addr) {
                Ok(endpoint) => endpoint,
                Err(e) => {
                    eprintln!("story: bad address: {e}");
                    return;
                }
            };
            let connect = || {
                let interceptor = auth_interceptor(token.clone());
                StoryServiceClient::with_interceptor(endpoint.connect_lazy(), interceptor)
            };
            let mut client = connect();
            let mut todo = StoryCommand::Refresh;
            loop {
                let answer = match todo {
                    StoryCommand::Refresh => client.get_story(GetStoryRequest {}).await,
                    StoryCommand::FinishTalk(step) => {
                        let request = FinishTalkRequest { step: step.into() };
                        client.finish_talk(request).await
                    }
                };
                match answer {
                    Ok(answer) => {
                        let _ = progress.send(answer.into_inner().finished_step);
                    }
                    Err(e) => {
                        eprintln!("story: {}", e.message());
                        if e.code() == tonic::Code::Unavailable {
                            // Both requests are safe to repeat.
                            tokio::time::sleep(RETRY_AFTER).await;
                            // This server may be cut off while others work.
                            client = connect();
                            continue;
                        }
                    }
                }
                todo = match commands.recv().await {
                    Some(next) => next,
                    None => return,
                };
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_speaker_has_a_figure() {
        let steps = hakurei_content::steps().iter();
        let lines = steps.flat_map(|step| step.lines.iter().chain(step.after));
        for line in lines.chain(LOST).chain(DRAWN) {
            assert!(
                line.who.is_empty() || portrait(line.who).is_some(),
                "{}",
                line.who
            );
        }
    }

    fn find(place: &str) -> Option<&'static Place> {
        hakurei_content::find_place(place).map(|(_, place)| place)
    }

    fn at(finished: Option<&str>, place: &str) -> Story {
        Story {
            finished: Some(finished.map(String::from)),
            place: find(place),
            ..Story::default()
        }
    }

    #[test]
    fn hearing_a_talk_out_finishes_it() {
        let mut story = at(None, "lake_shore");
        story.open_talk();
        assert_eq!(story.scene, None, "Reimu is at the shrine");

        story.place = find("shrine_reimu");
        story.open_talk();
        let lines = story.scene.unwrap().lines.len();
        for _ in 1..lines {
            assert_eq!(story.next(), None);
        }
        assert_eq!(story.next(), Some("shrine_ledger"));
        assert_eq!(story.scene, None);
    }

    #[test]
    fn a_duel_speaks_before_and_after() {
        let mut story = at(Some("shrine_ledger"), "forest_marisa");
        assert_eq!(story.open_duel(), Some("skirmish"));
        assert_eq!(story.close(), None, "only winning finishes a duel");

        story.battle_over(false, false);
        assert_eq!(story.scene.unwrap().lines, LOST);
        story.battle_over(false, true);
        assert_eq!(story.scene.unwrap().lines, DRAWN);

        story.close();
        story.battle_over(true, false);
        assert_eq!(story.scene, None);
        story.progress(Some("forest_double".into()));
        let after = find_step("forest_double").unwrap().after;
        assert_eq!(story.scene.unwrap().lines, after);
    }

    #[test]
    fn a_story_that_is_off_wants_nothing() {
        let mut story = at(Some("shrine_ledger"), "forest_marisa");
        story.off = true;
        assert_eq!((story.step(), story.open_duel()), (None, None));
        assert_eq!(story.scene, None);
        story.off = false;
        assert_eq!(story.open_duel(), Some("skirmish"));
    }

    #[test]
    fn a_chapter_from_a_pack_rests_while_packs_are_off() {
        let mut story = at(Some("night_clock"), "bamboo_guide");
        story.packs_off = true;
        assert_eq!((story.step(), story.open_duel()), (None, None));
        // Also where the duel itself comes with the game.
        story.finished = Some(Some("village_archive".into()));
        assert_eq!(story.open_duel(), None);
        story.packs_off = false;
        assert_eq!(story.open_duel(), Some("bamboo_forest"));
    }

    #[test]
    fn a_duel_resumes_without_its_opening() {
        let mut story = at(Some("shrine_ledger"), "forest_marisa");
        assert_eq!(story.resume_duel(), Some("skirmish"));
        assert_eq!(story.scene, None);
        story.battle_over(false, false);
        assert_eq!(story.scene.unwrap().lines, LOST);
    }

    #[test]
    fn logging_in_repeats_nothing() {
        let mut story = Story::default();
        story.progress(Some("forest_double".into()));
        assert_eq!(story.scene, None);
        assert_eq!(story.step().unwrap().id, "lake_market");
    }

    #[test]
    fn other_battles_stay_out_of_the_story() {
        let mut story = at(Some("mansion_duel"), "lake_ice");
        assert_eq!(story.open_duel(), None);
        story.battle_over(false, false);
        assert_eq!(story.scene, None);
    }
}
