//! ErrandService: small things to do for the people of Gensokyo each day.

use std::time::SystemTime;

use hakurei_content::{Errand, Task, contested, errands_on, find_item, find_place};
use tonic::{Request, Response, Status};

use crate::errands::{ErrandStore, Finished, day, left_of_day};
use crate::social::{SocialServiceImpl, storage_failed};
use crate::world::errand_service_server::ErrandService;
use crate::world::{DoErrandRequest, ErrandView, Errands, Feature, GetErrandsRequest};

#[derive(Clone)]
pub struct ErrandServiceImpl {
    /// Who the players are, and where.
    pub social: SocialServiceImpl,
    pub errands: ErrandStore,
}

/// The name of whoever is at a place.
fn who(place: &str) -> &str {
    find_place(place).map_or(place, |(_, place)| place.name)
}

impl ErrandServiceImpl {
    async fn read(&self, day: i64, player: i64) -> Result<Errands, Status> {
        if !self.errands.remembers() {
            return Ok(Errands::default());
        }
        let begun = self.errands.of(day, player).await.map_err(storage_failed)?;
        let view = |errand: &Errand| ErrandView {
            errand: errand.id.into(),
            taken: begun.get(errand.id) == Some(&false),
            done: begun.get(errand.id) == Some(&true),
        };
        Ok(Errands {
            errands: errands_on(day).map(view).collect(),
            seconds_left: left_of_day(SystemTime::now()).as_secs(),
        })
    }

    /// Do the next part of an errand of a day where the player stands.
    pub async fn do_on(
        &self,
        day: i64,
        (subject, player): (&str, i64),
        id: &str,
    ) -> Result<Errands, Status> {
        let refused = |why: String| Err(Status::failed_precondition(why));
        let Some(errand) = errands_on(day).find(|errand| errand.id == id) else {
            return Err(Status::not_found("nobody asks for that today"));
        };
        let standing = self.social.locations.load(subject).await;
        let place = standing.map_err(storage_failed)?.spot.place();
        let is_at = |id: &str| place.is_some_and(|place| place.id == id);
        if let Task::Tell(to) = errand.task
            && !is_at(to)
        {
            if !is_at(errand.from) {
                return refused(format!("{} is not here", who(errand.from)));
            }
            let taken = self.errands.take(day, player, errand).await;
            if !taken.map_err(storage_failed)? {
                return refused(format!("you had this message for {} before", who(to)));
            }
            return self.read(day, player).await;
        }
        if matches!(errand.task, Task::Bring(..)) && !is_at(errand.from) {
            return refused(format!("{} is not here", who(errand.from)));
        }
        let features = &self.social.features;
        let faithful = features.is_on(Feature::FactionContests, subject).await;
        let asked_in = find_place(errand.from).map(|(zone, _)| zone.id);
        let faith = contested().find(|zone| faithful && Some(zone.id) == asked_in);
        let faith = faith.map(|zone| zone.id);
        let who_does = (subject, player);
        let finished = self.errands.finish(day, who_does, errand, faith).await;
        match (finished.map_err(storage_failed)?, errand.task) {
            (Finished::Yes, _) => self.read(day, player).await,
            (Finished::Lacking, Task::Bring(item, count)) => {
                let item = find_item(item).map_or(item, |item| item.name);
                refused(format!(
                    "{} wants {count} of this: {item}",
                    who(errand.from)
                ))
            }
            (_, Task::Tell(_)) => refused(format!("you have no message from {}", who(errand.from))),
            (Finished::NotOpen, _) => refused("you did this today".into()),
        }
    }
}

#[async_trait::async_trait]
impl ErrandService for ErrandServiceImpl {
    async fn get_errands(
        &self,
        request: Request<GetErrandsRequest>,
    ) -> Result<Response<Errands>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::Errands, &subject).await?;
        let today = day(SystemTime::now());
        Ok(Response::new(self.read(today, player.number).await?))
    }

    async fn do_errand(
        &self,
        request: Request<DoErrandRequest>,
    ) -> Result<Response<Errands>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::Errands, &subject).await?;
        let today = day(SystemTime::now());
        let id = request.into_inner().errand;
        let done = self.do_on(today, (&subject, player.number), &id).await?;
        Ok(Response::new(done))
    }
}
