//! IncidentService: what happens to all of Gensokyo this week, and the feast after
//! it.

use std::time::SystemTime;

use hakurei_content::FEAST_ZONE;
use tonic::{Request, Response, Status};

use crate::incidents::IncidentStore;
use crate::news::{left_of_week, this_week};
use crate::social::{SocialServiceImpl, storage_failed};
use crate::world::incident_service_server::IncidentService;
use crate::world::{FeastRequest, Feature, GetIncidentRequest, IncidentView};

#[derive(Clone)]
pub struct IncidentServiceImpl {
    /// Who the players are, and where.
    pub social: SocialServiceImpl,
    pub incidents: IncidentStore,
}

impl IncidentServiceImpl {
    async fn read(&self, week: i64, player: i64) -> Result<IncidentView, sqlx::Error> {
        let Some(course) = self.incidents.course(week).await? else {
            return Ok(IncidentView::default());
        };
        let (helped, feasted) = self.incidents.help(week, player).await?;
        Ok(IncidentView {
            incident: course.incident.id.into(),
            won: course.won,
            goal: course.goal,
            helped: helped as u64,
            feasted,
            seconds_left: left_of_week(SystemTime::now()).as_secs(),
        })
    }

    /// The feast of a week, whose incident must be over.
    pub async fn feast_of(
        &self,
        week: i64,
        (subject, player): (&str, i64),
    ) -> Result<IncidentView, Status> {
        let course = self.incidents.course(week).await.map_err(storage_failed)?;
        if !course.is_some_and(|course| course.over()) {
            return Err(Status::failed_precondition("there is no feast right now"));
        }
        let place = "the feast is";
        self.social.require_zone(subject, FEAST_ZONE, place).await?;
        let there = self.incidents.feast(week, (subject, player)).await;
        if !there.map_err(storage_failed)? {
            let why = "the feast is for those who helped, and only once";
            return Err(Status::failed_precondition(why));
        }
        self.read(week, player).await.map_err(storage_failed)
    }
}

#[async_trait::async_trait]
impl IncidentService for IncidentServiceImpl {
    async fn get_incident(
        &self,
        request: Request<GetIncidentRequest>,
    ) -> Result<Response<IncidentView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::SharedIncidents, &subject).await?;
        let view = self.read(this_week(), player.number).await;
        Ok(Response::new(view.map_err(storage_failed)?))
    }

    async fn feast(
        &self,
        request: Request<FeastRequest>,
    ) -> Result<Response<IncidentView>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::SharedIncidents, &subject).await?;
        let view = self
            .feast_of(this_week(), (&subject, player.number))
            .await?;
        Ok(Response::new(view))
    }
}
