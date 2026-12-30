//! OverworldService: players walk through Gensokyo (#78).
//!
//! The overworld is NOT the tactical sim (world-map.md): a walk is one checked
//! change of the player's saved position. The land comes from
//! `hakurei-content`, so adding a region never touches this file.

use hakurei_content::land;
use hakurei_core::world::grid::Coord;
use hakurei_gameserver::RoomError;
use tonic::{Request, Response, Status};

use crate::accounts::AccountStore;
use crate::auth;
use crate::battles::{Battles, Leave};
use crate::cluster::{self, Cluster};
use crate::features::Features;
use crate::locations::{LocationStore, Spot, Standing};
use crate::world::overworld_service_client::OverworldServiceClient;
use crate::world::overworld_service_server::OverworldService;
use crate::world::{
    self, Feature, GetLocationRequest, GiveUpRequest, Location, LookAroundRequest,
    LookAroundResponse, Occupant, WalkRequest,
};

#[derive(Clone)]
pub struct OverworldServiceImpl {
    pub locations: LocationStore,
    /// Who the others are. Their sign-in subjects stay on the server.
    pub accounts: AccountStore,
    pub battles: Battles,
    pub cluster: Cluster,
    pub features: Features,
}

fn storage_failed(e: sqlx::Error) -> Status {
    tracing::error!(error = %e, "overworld storage failed");
    Status::unavailable("storage failed, try again")
}

/// Why a walk did not happen.
enum Refused {
    Storage(sqlx::Error),
    Rules(Status),
}

impl From<sqlx::Error> for Refused {
    fn from(e: sqlx::Error) -> Self {
        Self::Storage(e)
    }
}

impl From<Refused> for Status {
    fn from(e: Refused) -> Self {
        match e {
            Refused::Storage(e) => storage_failed(e),
            Refused::Rules(status) => status,
        }
    }
}

fn wire(cell: Coord) -> Option<world::Coord> {
    Some(world::Coord {
        x: cell.x,
        y: cell.y,
    })
}

impl From<Standing> for Location {
    fn from(Standing { spot, battle }: Standing) -> Self {
        Self {
            zone_id: spot.zone.id.into(),
            cell: wire(spot.cell),
            place_id: spot.place().map(|p| p.id.into()).unwrap_or_default(),
            battle_id: battle,
        }
    }
}

/// Most steps of one walk. Clients send a long way in parts, so that others see
/// the player pass.
const LONGEST_WALK: u32 = 48;

/// Where a walk from `from` to `target` ends.
fn walk(from: Standing, target: Coord) -> Result<Spot, Refused> {
    let refused = |why: &str| Refused::Rules(Status::failed_precondition(why));
    if from.battle.is_some() {
        return Err(refused("finish your battle first"));
    }
    land()
        .path(from.spot.cell, target, LONGEST_WALK)
        .map(|_| Spot::at(target))
        .ok_or_else(|| refused("there is no way to that cell"))
}

#[async_trait::async_trait]
impl OverworldService for OverworldServiceImpl {
    async fn get_location(
        &self,
        request: Request<GetLocationRequest>,
    ) -> Result<Response<Location>, Status> {
        let subject = auth::require_subject(&request)?;
        let spot = self.locations.load(&subject).await;
        Ok(Response::new(spot.map_err(storage_failed)?.into()))
    }

    async fn walk(&self, request: Request<WalkRequest>) -> Result<Response<Location>, Status> {
        let subject = auth::require_subject(&request)?;
        self.features.require(Feature::Walking, &subject).await?;
        let target = request
            .into_inner()
            .target
            .ok_or_else(|| Status::invalid_argument("target is missing"))?;
        let target = Coord::new(target.x, target.y);
        let spot = self
            .locations
            .walk(&subject, |from| walk(from, target))
            .await?;
        Ok(Response::new(Standing::from(spot).into()))
    }

    async fn give_up(&self, request: Request<GiveUpRequest>) -> Result<Response<Location>, Status> {
        let subject = auth::require_subject(&request)?;
        let standing = self.locations.load(&subject).await;
        if let Some(battle) = standing.map_err(storage_failed)?.battle {
            let shared = self.locations.is_shared(battle, &subject).await;
            // Who spars may still wait alone, and loses nothing by stopping.
            let state = self.battles.peek(battle).await.ok().flatten();
            let spars = state.is_some_and(|state| state.sparring.is_some());
            if spars || shared.map_err(storage_failed)? {
                if let Some(peer) = self.cluster.peer_for(battle, &request)? {
                    let mut owner = OverworldServiceClient::new(peer.channel());
                    let left = owner.give_up(cluster::forward(request)).await;
                    return cluster::answer(left);
                }
                let leave = Leave {
                    subject: subject.clone(),
                };
                let left = match self.battles.ask(battle, leave).await {
                    // Nobody can play on there, so it ends as if they were alone.
                    Err(RoomError::Broken) => false,
                    left => left?,
                };
                if left {
                    let there = self.locations.load(&subject).await;
                    return Ok(Response::new(there.map_err(storage_failed)?.into()));
                }
            }
        }
        let there = self.locations.give_up(&subject).await;
        Ok(Response::new(there.map_err(storage_failed)?.into()))
    }

    async fn look_around(
        &self,
        request: Request<LookAroundRequest>,
    ) -> Result<Response<LookAroundResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let touched = self.locations.touch(&subject).await;
        if touched.map_err(storage_failed)? {
            // Others see only players who have a number.
            let account = self.accounts.get_or_create(&subject).await;
            account.map_err(storage_failed)?;
        }
        let here = self
            .locations
            .load(&subject)
            .await
            .map_err(storage_failed)?;
        let others = match self.features.is_on(Feature::NearbyPlayers, &subject).await {
            true => self.locations.others(here.spot.cell, &subject).await,
            false => Ok(Vec::new()),
        };
        let others = others.map_err(storage_failed)?;
        let subjects: Vec<_> = others.iter().map(|(subject, _)| subject.clone()).collect();
        let mut players = self
            .accounts
            .players(&subjects)
            .await
            .map_err(storage_failed)?;
        Ok(Response::new(LookAroundResponse {
            here: Some(here.into()),
            others: others
                .into_iter()
                .filter_map(|(subject, cell)| {
                    Some(Occupant {
                        cell: wire(cell),
                        player: Some(players.remove(&subject)?.into()),
                    })
                })
                .collect(),
        }))
    }
}
