//! StoryService: how far each player is in the story.
//!
//! The steps and their text are content (`hakurei_content::story`), which the
//! client has too. The server only decides when a step is finished: a talk when
//! the player stands at its place, a duel when they win it. Duels are credited
//! by `BattleStore` together with the end of the battle.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use hakurei_content::catalog;
use hakurei_content::story::{Objective, Step, current_step, find_step, step_won};
use hakurei_gameserver::pg::Pool;
use sqlx::PgConnection;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::features::Features;
use crate::locations::LocationStore;
use crate::world::story_service_server::StoryService;
use crate::world::{Feature, FinishTalkRequest, GetStoryRequest, StoryProgress};

/// The last finished step by subject.
#[derive(Clone, Default)]
pub struct StoryStore {
    mem: Arc<Mutex<HashMap<String, String>>>,
    pool: Option<Pool>,
}

impl StoryStore {
    pub fn new(pool: Option<Pool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// The last step the subject finished, or `None` before the first one.
    pub async fn finished(&self, subject: &str) -> Result<Option<String>, sqlx::Error> {
        match &self.pool {
            Some(pool) => {
                sqlx::query_scalar("SELECT finished FROM story WHERE subject = $1")
                    .bind(subject)
                    .fetch_optional(pool)
                    .await
            }
            None => Ok(self.mem.lock().unwrap().get(subject).cloned()),
        }
    }

    /// Finish `step`, if `before` is still the last finished one. Otherwise
    /// another request came first and nothing changes.
    async fn finish(
        &self,
        subject: &str,
        before: Option<&str>,
        step: &Step,
    ) -> Result<(), sqlx::Error> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            if mem.get(subject).map(String::as_str) == before {
                mem.insert(subject.to_string(), step.id.to_string());
            }
            return Ok(());
        };
        sqlx::query(
            "INSERT INTO story (subject, finished) VALUES ($1, $3) \
             ON CONFLICT (subject) DO UPDATE \
             SET finished = EXCLUDED.finished, updated = now() \
             WHERE story.finished = $2",
        )
        .bind(subject)
        .bind(before)
        .bind(step.id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Finish `step` inside the caller's transaction after its duel was won, if
    /// it is still the subject's current one.
    pub(crate) async fn credit(
        tx: &mut PgConnection,
        subject: &str,
        step: &str,
    ) -> Result<(), sqlx::Error> {
        // The story opens with a talk, so who waits for a win has a row.
        let finished: Option<String> =
            sqlx::query_scalar("SELECT finished FROM story WHERE subject = $1 FOR UPDATE")
                .bind(subject)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(step) = step_won(finished.as_deref(), step) {
            sqlx::query("UPDATE story SET finished = $2, updated = now() WHERE subject = $1")
                .bind(subject)
                .bind(step.id)
                .execute(tx)
                .await?;
        }
        Ok(())
    }

    /// The same without a database.
    pub fn credit_in_memory(&self, subject: &str, step: &str) {
        let mut mem = self.mem.lock().unwrap();
        let finished = mem.get(subject).map(String::as_str);
        if let Some(step) = step_won(finished, step) {
            mem.insert(subject.to_string(), step.id.to_string());
        }
    }
}

#[derive(Clone)]
pub struct StoryServiceImpl {
    pub story: StoryStore,
    pub locations: LocationStore,
    pub features: Features,
}

fn storage_failed(e: sqlx::Error) -> Status {
    tracing::error!(error = %e, "story storage failed");
    Status::unavailable("storage failed, try again")
}

impl StoryServiceImpl {
    async fn progress(&self, subject: &str) -> Result<Response<StoryProgress>, Status> {
        let finished_step = self.story.finished(subject).await.map_err(storage_failed)?;
        Ok(Response::new(StoryProgress { finished_step }))
    }
}

#[async_trait::async_trait]
impl StoryService for StoryServiceImpl {
    async fn get_story(
        &self,
        request: Request<GetStoryRequest>,
    ) -> Result<Response<StoryProgress>, Status> {
        let subject = auth::require_subject(&request)?;
        self.progress(&subject).await
    }

    async fn finish_talk(
        &self,
        request: Request<FinishTalkRequest>,
    ) -> Result<Response<StoryProgress>, Status> {
        let subject = auth::require_subject(&request)?;
        self.features.require(Feature::Story, &subject).await?;
        let id = request.into_inner().step;
        let step = find_step(&id)
            .ok_or_else(|| Status::invalid_argument(format!("unknown story step {id:?}")))?;
        if catalog().is_packed(step.id) {
            self.features
                .require(Feature::ContentPacks, &subject)
                .await?;
        }
        let before = self
            .story
            .finished(&subject)
            .await
            .map_err(storage_failed)?;
        if before.as_deref() == Some(step.id) {
            // A client that did not hear our first answer asks again.
            return self.progress(&subject).await;
        }
        if current_step(before.as_deref()) != Some(step) {
            return Err(Status::failed_precondition(format!(
                "{id:?} is not the current story step"
            )));
        }
        if step.objective != Objective::Talk {
            return Err(Status::failed_precondition(format!(
                "{id:?} is finished by winning its duel"
            )));
        }
        let standing = self
            .locations
            .load(&subject)
            .await
            .map_err(storage_failed)?;
        if standing.spot.place().map(|p| p.id) != Some(step.place) {
            return Err(Status::failed_precondition(format!(
                "{id:?} takes place at {:?}",
                step.place
            )));
        }
        self.story
            .finish(&subject, before.as_deref(), step)
            .await
            .map_err(storage_failed)?;
        self.progress(&subject).await
    }
}
