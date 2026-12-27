//! OverworldService: players walk through Gensokyo (#78).
//!
//! The overworld is NOT the tactical sim (world-map.md): a walk is one checked
//! change of the player's saved position. The maps and the ways between them
//! come from `hakurei-content::ZONES`, so adding a region never touches this
//! file.

use hakurei_content::{PlaceKind, find_zone};
use hakurei_core::world::grid::Coord;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::locations::{LocationStore, Spot, Standing};
use crate::world::overworld_service_server::OverworldService;
use crate::world::{
    self, GetLocationRequest, GetZoneRosterRequest, GetZoneRosterResponse, GiveUpRequest, Location,
    Occupant, TravelRequest, WalkRequest,
};

#[derive(Clone, Default)]
pub struct OverworldServiceImpl {
    pub locations: LocationStore,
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

/// Where a walk from `from` to `target` ends. The way through an exit ends at
/// the exit that leads back.
fn walk(from: Standing, target: Coord) -> Result<Spot, Refused> {
    let refused = |why: &str| Refused::Rules(Status::failed_precondition(why));
    if from.battle.is_some() {
        return Err(refused("finish your battle first"));
    }
    let from = from.spot;
    if from.zone.path(from.cell, target).is_none() {
        return Err(refused("there is no way to that cell"));
    }
    let on_target = Spot {
        cell: target,
        ..from
    };
    let Some(PlaceKind::Exit { to }) = on_target.place().map(|p| p.kind) else {
        return Ok(on_target);
    };
    let zone = find_zone(to).ok_or_else(|| refused("that way is closed"))?;
    let back = zone
        .exit_to(from.zone.id)
        .ok_or_else(|| refused("that way is closed"))?;
    Ok(Spot {
        zone,
        cell: back.cell(),
    })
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
        let there = self.locations.give_up(&subject).await;
        Ok(Response::new(there.map_err(storage_failed)?.into()))
    }

    async fn travel(&self, request: Request<TravelRequest>) -> Result<Response<Location>, Status> {
        let subject = auth::require_subject(&request)?;
        let target = request.into_inner().target_zone;
        if find_zone(&target).is_none() {
            return Err(Status::invalid_argument(format!("unknown zone {target:?}")));
        }
        let spot = self
            .locations
            .walk(&subject, |from| match from.spot.zone.exit_to(&target) {
                Some(exit) => walk(from, exit.cell()),
                None => Err(Refused::Rules(Status::failed_precondition(format!(
                    "{:?} is not adjacent to {target:?}",
                    from.spot.zone.id
                )))),
            })
            .await?;
        Ok(Response::new(Standing::from(spot).into()))
    }

    async fn get_zone_roster(
        &self,
        request: Request<GetZoneRosterRequest>,
    ) -> Result<Response<GetZoneRosterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        self.locations
            .touch(&subject)
            .await
            .map_err(storage_failed)?;
        let here = self
            .locations
            .load(&subject)
            .await
            .map_err(storage_failed)?;
        let others = self
            .locations
            .others(here.spot.zone, &subject)
            .await
            .map_err(storage_failed)?;
        Ok(Response::new(GetZoneRosterResponse {
            here: Some(here.into()),
            others: others
                .into_iter()
                .map(|(subject, cell)| Occupant {
                    subject,
                    cell: wire(cell),
                })
                .collect(),
        }))
    }
}
