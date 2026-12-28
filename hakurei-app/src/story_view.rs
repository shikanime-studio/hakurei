//! The story in the client: the quest line on the world screen, and the dialogue
//! box over whatever screen is showing. The text is content; the server says
//! how far the player is.

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled,
};
use hakurei_client::world::story_service_client::StoryServiceClient;
use hakurei_client::world::{FinishTalkRequest, GetStoryRequest};
use hakurei_content::Place;
use hakurei_content::story::{
    DRAWN, LOST, Line, Objective, Step, current_step, find_step, story_fight,
};
use hakurei_core::world::Coord;
use tokio::sync::mpsc;

use crate::net::{ProjectionWorld, TokenSlot, auth_interceptor};

/// Pause before asking a server again that did not answer.
const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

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
    /// The place the player can use.
    place: Option<&'static Place>,
    scene: Option<Scene>,
    /// The scenario of the story duel being played.
    duel: Option<&'static str>,
}

impl Story {
    fn step(&self) -> Option<&'static Step> {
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
    challenge: mpsc::UnboundedSender<&'static Place>,
}

impl StoryView {
    pub fn new(
        cmd_tx: mpsc::UnboundedSender<StoryCommand>,
        challenge: mpsc::UnboundedSender<&'static Place>,
    ) -> Self {
        Self {
            story: Story::default(),
            over: false,
            cmd_tx,
            challenge,
        }
    }

    pub fn progress(&mut self, finished: Option<String>, cx: &mut Context<Self>) {
        self.story.progress(finished);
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

    /// The cell of the land where the story continues.
    pub fn goal(&self) -> Option<Coord> {
        let (zone, place) = self.story.step()?.at();
        Some(zone.cell(place.pos))
    }

    /// The scenario of the current step, if its duel is fought at `place`.
    pub fn duel_at(&self, place: &Place) -> Option<&'static str> {
        story_fight(self.story.finished.as_ref()?.as_deref(), place.id)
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

fn button(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    gpui::div()
        .id(id)
        .px_4()
        .py_2()
        .border_1()
        .rounded_md()
        .border_color(gpui::rgb(0xcc4444))
        .cursor_pointer()
        .text_sm()
        .child(label)
}

/// The dialogue box. Nothing while nobody speaks.
impl Render for StoryView {
    fn render(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(scene) = self.story.scene else {
            return gpui::div().into_any_element();
        };
        let line = scene.lines[scene.at];
        let last = scene.at + 1 == scene.lines.len();
        gpui::div()
            .absolute()
            .inset_0()
            // Clicks belong to the dialogue, not to the board under it.
            .occlude()
            .bg(gpui::rgba(0x00000099))
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .pb_8()
            .child(
                gpui::div()
                    .w(gpui::px(760.0))
                    .min_h(gpui::px(170.0))
                    .p_5()
                    .border_1()
                    .border_color(gpui::rgb(0x8a6d3b))
                    .rounded_lg()
                    .bg(gpui::rgb(0x1a171f))
                    .flex()
                    .flex_col()
                    .gap_3()
                    // Narration has no speaker.
                    .children((!line.who.is_empty()).then(|| {
                        gpui::div()
                            .text_sm()
                            .text_color(gpui::rgb(0xffd479))
                            .child(line.who)
                    }))
                    .child(
                        gpui::div()
                            .flex_1()
                            .text_lg()
                            .text_color(gpui::rgb(0xe8e0d0))
                            .child(line.text),
                    )
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                button("story-next", if last { "Close" } else { "Next" }).on_click(
                                    cx.listener(|view, _, _, cx| {
                                        let talk = view.story.next();
                                        view.finish(talk, cx);
                                    }),
                                ),
                            )
                            .child(if last {
                                gpui::div().into_any_element()
                            } else {
                                button("story-skip", "Skip")
                                    .border_color(gpui::rgb(0x555555))
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        let talk = view.story.close();
                                        view.finish(talk, cx);
                                    }))
                                    .into_any_element()
                            })
                            .child(
                                gpui::div()
                                    .text_xs()
                                    .text_color(gpui::rgb(0x8a8f98))
                                    .child(format!("{} / {}", scene.at + 1, scene.lines.len())),
                            ),
                    ),
            )
            .into_any_element()
    }
}

/// The quest line of the world screen: the chapter, what to do now, and the way
/// into the conversation once the player is there.
pub fn goal_line(view: &Entity<StoryView>, cx: &App) -> AnyElement {
    let story = &view.read(cx).story;
    if story.finished.is_none() {
        return gpui::div().into_any_element();
    }
    let (title, goal) = match story.step() {
        Some(step) => (step.chapter().title, step.goal),
        None => (
            "The story rests here",
            "Every zone stays open for duels. The next chapter is still being written.",
        ),
    };
    let action = match story.step().map(|s| s.objective) {
        Some(Objective::Talk) if story.at_step() => {
            let view = view.clone();
            button("story-talk", "Talk")
                .on_click(move |_, _, cx| {
                    view.update(cx, |view, cx| {
                        view.story.open_talk();
                        cx.notify();
                    });
                })
                .into_any_element()
        }
        Some(Objective::Win(_)) if story.at_step() => {
            let view = view.clone();
            button("story-duel", "Duel")
                .on_click(move |_, _, cx| {
                    let view = view.read(cx);
                    if let Some(place) = view.story.place {
                        let _ = view.challenge.send(place);
                    }
                })
                .into_any_element()
        }
        _ => gpui::div().into_any_element(),
    };
    gpui::div()
        .w_full()
        .pl_4()
        // Clear of the help button in the corner.
        .pr_16()
        .py_2()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .bg(gpui::rgb(0x1a171f))
        .child(
            gpui::div()
                .flex()
                .flex_col()
                .child(
                    gpui::div()
                        .text_xs()
                        .text_color(gpui::rgb(0xcc8844))
                        .child(title),
                )
                .child(gpui::div().text_sm().child(goal)),
        )
        .child(action)
        .into_any_element()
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
            let channel = match hakurei_client::endpoint(&addr) {
                Ok(endpoint) => endpoint.connect_lazy(),
                Err(e) => {
                    eprintln!("story: bad address: {e}");
                    return;
                }
            };
            let mut client = StoryServiceClient::with_interceptor(channel, auth_interceptor(token));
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
