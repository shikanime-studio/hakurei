//! ContestService: which side a player supports, and how the contests stand.

use std::time::SystemTime;

use hakurei_content::{SIDES, Side, contested, find_side};
use tonic::{Request, Response, Status};

use crate::contests::{ContestStore, Standings, leader};
use crate::news::{left_of_week, this_week};
use crate::social::{SocialServiceImpl, storage_failed};
use crate::world::contest_service_server::ContestService;
use crate::world::{Contest, Contests, Feature, GetContestsRequest, Standing, SupportRequest};

#[derive(Clone)]
pub struct ContestServiceImpl {
    /// Who the players are.
    pub social: SocialServiceImpl,
    pub contests: ContestStore,
}

pub(crate) fn contest(zone: &str, standings: &Standings, leader: Option<&Side>) -> Contest {
    let standings = SIDES.iter().zip(standings);
    Contest {
        zone: zone.into(),
        standings: standings
            .map(|(side, faith)| Standing {
                side: side.id.into(),
                faith: *faith as u64,
            })
            .collect(),
        leader: leader.map(|side| side.id.into()).unwrap_or_default(),
    }
}

/// What the sides earned in a week that is over, or nothing without a database.
pub(crate) async fn results(
    contests: &ContestStore,
    week: i64,
) -> Result<Vec<Contest>, sqlx::Error> {
    let mut results = Vec::new();
    if !contests.remembers() {
        return Ok(results);
    }
    for zone in contested() {
        let standings = contests.standings(week, zone.id).await?;
        results.push(contest(zone.id, &standings, leader(&standings)));
    }
    Ok(results)
}

impl ContestServiceImpl {
    async fn read(&self, player: i64) -> Result<Contests, sqlx::Error> {
        let week = this_week();
        let mut regions = Vec::new();
        for zone in contested() {
            let standings = self.contests.standings(week, zone.id).await?;
            let leads = self.contests.leader(week, zone.id).await?;
            regions.push(contest(zone.id, &standings, leads));
        }
        let support = self.contests.support(player).await?;
        let side = support.side.map(|side| side.id.into());
        Ok(Contests {
            contests: regions,
            side: side.unwrap_or_default(),
            earned: self.contests.earned(week, player).await? as u64,
            chosen: support.week == Some(week),
            seconds_left: left_of_week(SystemTime::now()).as_secs(),
        })
    }
}

#[async_trait::async_trait]
impl ContestService for ContestServiceImpl {
    async fn get_contests(
        &self,
        request: Request<GetContestsRequest>,
    ) -> Result<Response<Contests>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::FactionContests, &subject).await?;
        let contests = self.read(player.number).await.map_err(storage_failed)?;
        Ok(Response::new(contests))
    }

    async fn support(
        &self,
        request: Request<SupportRequest>,
    ) -> Result<Response<Contests>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let side = request.into_inner().side;
        let features = &self.social.features;
        if side.is_empty() {
            let left = self.contests.leave(player.number).await;
            left.map_err(storage_failed)?;
            // Leaving always works, but it does not show what is switched off.
            if !features.is_on(Feature::FactionContests, &subject).await {
                return Ok(Response::new(Contests::default()));
            }
        } else {
            features.require(Feature::FactionContests, &subject).await?;
            let side =
                find_side(&side).ok_or_else(|| Status::not_found("there is no such side"))?;
            let chosen = self.contests.choose(this_week(), player.number, side).await;
            if !chosen.map_err(storage_failed)? {
                let why = "you can choose a side once a week, and again on Monday";
                return Err(Status::failed_precondition(why));
            }
        }
        let contests = self.read(player.number).await.map_err(storage_failed)?;
        Ok(Response::new(contests))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn without_a_database_no_issue_has_results() {
        let results = results(&ContestStore::default(), 1).await.unwrap();
        assert_eq!(results, []);
    }
}
