//! RankService: how good everybody is at ranked duels.

use hakurei_content::FIRST_RATING;
use tonic::{Request, Response, Status};

use crate::ranks::{RankStore, Record};
use crate::social::{SocialServiceImpl, storage_failed};
use crate::world::rank_service_server::RankService;
use crate::world::{Feature, GetRankingRequest, Player, RankedPlayer, Ranking};

#[derive(Clone)]
pub struct RankServiceImpl {
    /// Who the players are.
    pub social: SocialServiceImpl,
    pub ranks: RankStore,
}

fn ranked(player: Player, record: Record, place: u64) -> RankedPlayer {
    RankedPlayer {
        player: Some(player),
        rating: record.rating,
        won: record.won as u64,
        lost: record.lost as u64,
        drawn: record.drawn as u64,
        place,
    }
}

#[async_trait::async_trait]
impl RankService for RankServiceImpl {
    async fn get_ranking(
        &self,
        request: Request<GetRankingRequest>,
    ) -> Result<Response<Ranking>, Status> {
        let (subject, player) = self.social.caller(&request).await?;
        let features = &self.social.features;
        features.require(Feature::RankedDuels, &subject).await?;
        let number = player.number;
        let own = self.ranks.record(number).await.map_err(storage_failed)?;
        let own = match own {
            Some((record, better)) => ranked(player.into(), record, better as u64 + 1),
            None => RankedPlayer {
                player: Some(player.into()),
                rating: FIRST_RATING,
                ..Default::default()
            },
        };
        let best = self.ranks.best().await.map_err(storage_failed)?;
        let blocked = self.social.blocks.blocked_by(number).await;
        let blocked = blocked.map_err(storage_failed)?;
        let numbers: Vec<i64> = best.iter().map(|record| record.player).collect();
        let named = self.social.accounts.by_number(&numbers).await;
        let named = named.map_err(storage_failed)?;
        let place = |rating| best.iter().filter(|r| r.rating > rating).count() as u64 + 1;
        let best = best.iter().filter_map(|record| {
            if blocked.contains(&record.player) {
                return None;
            }
            let (_, player) = named.iter().find(|(_, p)| p.number == record.player)?;
            Some(ranked(player.clone().into(), *record, place(record.rating)))
        });
        let waiting = self.ranks.waiting(number).await.map_err(storage_failed)?;
        Ok(Response::new(Ranking {
            own: Some(own),
            best: best.collect(),
            waiting: waiting.is_some(),
        }))
    }
}
