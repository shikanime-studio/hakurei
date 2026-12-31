//! NewsService: the weekly newspaper, and the donation box it reports on.

use hakurei_content::DONATION_ZONE;
use tonic::{Request, Response, Status};

use crate::contest_service::results;
use crate::contests::ContestStore;
use crate::incidents::IncidentStore;
use crate::news::{NewsStore, this_week};
use crate::social::{SocialServiceImpl, storage_failed};
use crate::world::news_service_server::NewsService;
use crate::world::{
    DonateRequest, DonateResponse, Donor, DuelCount, Feature, FirstWin, GetNewspaperRequest,
    Helper, IncidentReport, Newspaper, Player,
};

/// The most that somebody can give at once.
const DONATION_MAX: u32 = 1000;

#[derive(Clone)]
pub struct NewsServiceImpl {
    /// Who the players are, and where.
    pub social: SocialServiceImpl,
    pub news: NewsStore,
    pub contests: ContestStore,
    pub incidents: IncidentStore,
}

#[async_trait::async_trait]
impl NewsService for NewsServiceImpl {
    async fn get_newspaper(
        &self,
        request: Request<GetNewspaperRequest>,
    ) -> Result<Response<Newspaper>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::Newspaper, &subject).await?;
        let latest = this_week() - 1;
        let issue = match i64::from(request.into_inner().issue) {
            0 => latest,
            issue if issue <= latest => issue,
            _ => return Err(Status::not_found("that issue is not printed yet")),
        };
        if issue < 1 {
            return Ok(Response::new(Newspaper::default()));
        }
        let news = self.news.read(issue).await.map_err(storage_failed)?;
        let contests = match features.is_on(Feature::FactionContests, &subject).await {
            true => results(&self.contests, issue).await,
            false => Ok(Vec::new()),
        };
        let contests = contests.map_err(storage_failed)?;
        let incident = match features.is_on(Feature::SharedIncidents, &subject).await {
            true => self.incidents.course(issue).await.map_err(storage_failed)?,
            false => None,
        };
        let helpers = match incident {
            Some(_) => self.incidents.helpers(issue).await,
            None => Ok(Vec::new()),
        };
        let helpers = helpers.map_err(storage_failed)?;
        let blocked = self.social.blocks.blocked_by(player.number).await;
        let blocked = blocked.map_err(storage_failed)?;
        let named = news.first_wins.iter().flat_map(|(_, winners)| winners);
        let named: Vec<i64> = named
            .chain(news.donors.iter().map(|(player, _)| player))
            .chain(helpers.iter().map(|(player, _)| player))
            .filter(|number| !blocked.contains(number))
            .copied()
            .collect();
        let named = self.social.accounts.by_number(&named).await;
        let named = named.map_err(storage_failed)?;
        let find = |number: i64| -> Option<Player> {
            let (_, player) = named.iter().find(|(_, player)| player.number == number)?;
            Some(player.clone().into())
        };
        let first_wins = news.first_wins.into_iter();
        let first_wins = first_wins.map(|(scenario, winners)| FirstWin {
            scenario,
            winners: winners.into_iter().filter_map(find).collect(),
        });
        let hardest = news.hardest.into_iter();
        let hardest = hardest.map(|(scenario, won, lost)| DuelCount {
            scenario,
            won: won as u64,
            lost: lost as u64,
        });
        let donors = news.donors.into_iter().filter_map(|(number, offerings)| {
            Some(Donor {
                player: Some(find(number)?),
                offerings: offerings as u64,
            })
        });
        let helpers = helpers.into_iter().filter_map(|(number, won)| {
            Some(Helper {
                player: Some(find(number)?),
                won: won as u64,
            })
        });
        let incident = incident.map(|course| IncidentReport {
            incident: course.incident.id.into(),
            over: course.over(),
            won: course.won,
            helpers: helpers.collect(),
        });
        Ok(Response::new(Newspaper {
            incident,
            latest: latest as u32,
            issue: issue as u32,
            // Without the readable names, there is nothing to say about a win.
            first_wins: first_wins.filter(|win| !win.winners.is_empty()).collect(),
            hardest: hardest.collect(),
            duels: news.duels as u64,
            donors: donors.collect(),
            offerings: news.offerings as u64,
            contests,
        }))
    }

    async fn donate(
        &self,
        request: Request<DonateRequest>,
    ) -> Result<Response<DonateResponse>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::Donations, &subject).await?;
        let offerings = request.into_inner().offerings;
        if !(1..=DONATION_MAX).contains(&offerings) {
            let why = format!("give 1 to {DONATION_MAX} offerings at once");
            return Err(Status::invalid_argument(why));
        }
        let place = "the donation box is";
        self.social
            .require_zone(&subject, DONATION_ZONE, place)
            .await?;
        let who = (subject.as_str(), player.number);
        let given = self.news.donate(this_week(), who, offerings).await;
        let given = given
            .map_err(storage_failed)?
            .ok_or_else(|| Status::failed_precondition("you do not have enough offerings"))?;
        Ok(Response::new(DonateResponse {
            this_week: given as u64,
        }))
    }
}
