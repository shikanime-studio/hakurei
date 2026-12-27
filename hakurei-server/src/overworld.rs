//! OverworldService: server-authoritative zone positions (#78 slice 1, #83).
//!
//! The overworld is NOT the tactical sim (world-map.md): travel is a cheap
//! state change keyed by authenticated subject. Adjacency comes from
//! `hakurei-content::ZONES`, so adding a region never touches this file.
//! Each position is one database row, so every server sees the same overworld.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sqlx::PgPool;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::world::overworld_service_server::OverworldService;
use crate::world::{
    EngageEncounterRequest, EngageEncounterResponse, GetLocationRequest, GetLocationResponse,
    GetZoneRosterRequest, GetZoneRosterResponse, ResolveEncounterRequest, ResolveEncounterResponse,
    TravelRequest, TravelResponse,
};
use hakurei_content::{ZONE_SHRINE, Zone, find_zone};

/// Login/return point (lore §6: crossing the barrier).
pub const LOGIN_ZONE: &str = ZONE_SHRINE;

/// A player who asked for nothing in the overworld for this long is no longer
/// listed in their zone. They still stand there when they return.
const PRESENT_FOR: Duration = Duration::from_secs(15 * 60);
/// Most names one roster lists. The shrine is everyone's login zone.
const ROSTER_LIMIT: usize = 200;

#[derive(Clone, Default)]
pub struct OverworldServiceImpl {
    /// Subject to zone and last seen, when there is no database.
    mem: Arc<Mutex<HashMap<String, (String, Instant)>>>,
    pool: Option<PgPool>,
}

fn storage_failed(e: sqlx::Error) -> Status {
    tracing::error!(error = %e, "overworld storage failed");
    Status::unavailable("storage failed, try again")
}

impl OverworldServiceImpl {
    pub fn new(pool: Option<PgPool>) -> Self {
        Self {
            mem: Arc::default(),
            pool,
        }
    }

    /// The zone a subject stands in. New subjects start at the login zone.
    pub async fn zone_of(&self, subject: &str) -> Result<String, Status> {
        let zone = match &self.pool {
            Some(pool) => sqlx::query_scalar("SELECT zone FROM location WHERE subject = $1")
                .bind(subject)
                .fetch_optional(pool)
                .await
                .map_err(storage_failed)?,
            None => {
                let mem = self.mem.lock().unwrap();
                mem.get(subject).map(|(zone, _)| zone.clone())
            }
        };
        Ok(zone.unwrap_or_else(|| LOGIN_ZONE.to_string()))
    }

    async fn zone(&self, subject: &str) -> Result<&'static Zone, Status> {
        let id = self.zone_of(subject).await?;
        find_zone(&id).ok_or_else(|| Status::internal(format!("subject in unknown zone {id:?}")))
    }

    /// Put a subject into `to` and mark them present, if they still stand in
    /// `from`. Returns whether they did.
    async fn place(&self, subject: &str, from: &str, to: &str) -> Result<bool, Status> {
        let Some(pool) = &self.pool else {
            let mut mem = self.mem.lock().unwrap();
            let here = mem.get(subject).map_or(LOGIN_ZONE, |(zone, _)| zone);
            let placed = here == from;
            if placed {
                mem.insert(subject.to_string(), (to.to_string(), Instant::now()));
            }
            return Ok(placed);
        };
        // A subject without a row stands in the login zone, so the insert only
        // happens for a `from` that allows it.
        let done = sqlx::query(
            "INSERT INTO location (subject, zone) SELECT $1, $3 \
             WHERE $2 = $4 OR EXISTS (SELECT 1 FROM location WHERE subject = $1) \
             ON CONFLICT (subject) DO UPDATE SET zone = EXCLUDED.zone, seen = now() \
             WHERE location.zone = $2",
        )
        .bind(subject)
        .bind(from)
        .bind(to)
        .bind(LOGIN_ZONE)
        .execute(pool)
        .await
        .map_err(storage_failed)?;
        Ok(done.rows_affected() == 1)
    }

    /// Who is present in a zone, sorted, so that every client polling the same
    /// zone lists the same names.
    async fn present(&self, zone: &str) -> Result<Vec<String>, Status> {
        let Some(pool) = &self.pool else {
            let mem = self.mem.lock().unwrap();
            let mut names: Vec<_> = mem
                .iter()
                .filter(|(_, (z, seen))| z == zone && seen.elapsed() < PRESENT_FOR)
                .map(|(subject, _)| subject.clone())
                .collect();
            names.sort();
            names.truncate(ROSTER_LIMIT);
            return Ok(names);
        };
        sqlx::query_scalar(
            "SELECT subject FROM location \
             WHERE zone = $1 AND seen > now() - make_interval(secs => $2) \
             ORDER BY subject COLLATE \"C\" LIMIT $3",
        )
        .bind(zone)
        .bind(PRESENT_FOR.as_secs_f64())
        .bind(ROSTER_LIMIT as i64)
        .fetch_all(pool)
        .await
        .map_err(storage_failed)
    }
}

/// Another request of the same player moved them first.
fn moved_meanwhile() -> Status {
    Status::aborted("you moved in the meantime, try again")
}

#[async_trait::async_trait]
impl OverworldService for OverworldServiceImpl {
    async fn get_location(
        &self,
        request: Request<GetLocationRequest>,
    ) -> Result<Response<GetLocationResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        Ok(Response::new(GetLocationResponse {
            zone_id: self.zone_of(&subject).await?,
        }))
    }

    async fn travel(
        &self,
        request: Request<TravelRequest>,
    ) -> Result<Response<TravelResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let target = request.into_inner().target_zone;

        // Unknown zone: reject loudly rather than teleporting into the void.
        let zone = find_zone(&target)
            .ok_or_else(|| Status::invalid_argument(format!("unknown zone {target:?}")))?;

        // Adjacency-only travel (no teleport; Yukari cards may grant
        // exceptions later).
        let here = self.zone(&subject).await?;
        if !here.links.contains(&zone.id) {
            return Err(Status::failed_precondition(format!(
                "{:?} is not adjacent to {:?}",
                here.id, zone.id
            )));
        }
        if !self.place(&subject, here.id, zone.id).await? {
            return Err(moved_meanwhile());
        }
        Ok(Response::new(TravelResponse {
            zone_id: zone.id.to_string(),
        }))
    }

    async fn engage_encounter(
        &self,
        request: Request<EngageEncounterRequest>,
    ) -> Result<Response<EngageEncounterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let zone = self.zone(&subject).await?;

        // Hub zones have no encounter; engaging one is a client bug.
        let scenario = zone.encounter.ok_or_else(|| {
            Status::failed_precondition(format!("{:?} has no encounter", zone.id))
        })?;

        Ok(Response::new(EngageEncounterResponse {
            scenario: scenario.to_string(),
            zone_id: zone.id.to_string(),
        }))
    }

    async fn resolve_encounter(
        &self,
        request: Request<ResolveEncounterRequest>,
    ) -> Result<Response<ResolveEncounterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let here = self.zone_of(&subject).await?;

        // Non-lethal canon (#85): defeat is a retreat across the barrier —
        // the party wakes at the shrine. Victory keeps them where they fought.
        let victory = request.into_inner().victory;
        let home = if victory { &here } else { LOGIN_ZONE };
        if !self.place(&subject, &here, home).await? {
            return Err(moved_meanwhile());
        }
        Ok(Response::new(ResolveEncounterResponse {
            zone_id: home.to_string(),
        }))
    }

    async fn get_zone_roster(
        &self,
        request: Request<GetZoneRosterRequest>,
    ) -> Result<Response<GetZoneRosterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let here = self.zone_of(&subject).await?;
        // Asking who is here is what makes the caller present.
        if !self.place(&subject, &here, &here).await? {
            return Err(moved_meanwhile());
        }
        Ok(Response::new(GetZoneRosterResponse {
            occupants: self.present(&here).await?,
            zone_id: here,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tonic::IntoRequest;

    fn req<T>(subject: &str) -> Request<T>
    where
        T: Default,
    {
        let mut r = T::default().into_request();
        // Mirror auth::require_subject's extension contract (the interceptor
        // inserts the verified subject there in dev mode).
        r.extensions_mut().insert(subject.to_string());
        r
    }

    #[tokio::test]
    async fn login_defaults_to_shrine() {
        let svc = OverworldServiceImpl::default();
        let res = svc
            .get_location(req::<GetLocationRequest>("reimu"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(res.zone_id, "hakurei_shrine");
    }

    #[tokio::test]
    async fn unknown_zone_rejected() {
        let svc = OverworldServiceImpl::default();
        let mut r = TravelRequest {
            target_zone: "the_moon".into(),
        }
        .into_request();
        r.extensions_mut().insert("reimu".to_string());
        assert!(svc.travel(r).await.is_err());
    }

    #[tokio::test]
    async fn non_adjacent_travel_rejected_adjacent_accepted() {
        let svc = OverworldServiceImpl::default();

        // shrine -> SDM is not adjacent (the lake sits between): rejected.
        let mut r = TravelRequest {
            target_zone: "scarlet_devil_mansion".into(),
        }
        .into_request();
        r.extensions_mut().insert("reimu".to_string());
        assert!(
            svc.travel(r).await.is_err(),
            "shrine -> SDM must be non-adjacent"
        );

        // shrine -> misty_lake IS adjacent: accepted.
        let mut r = TravelRequest {
            target_zone: "misty_lake".into(),
        }
        .into_request();
        r.extensions_mut().insert("reimu".to_string());
        let res = svc.travel(r).await.unwrap().into_inner();
        assert_eq!(res.zone_id, "misty_lake");

        // GetLocation round-trips the move.
        let loc = svc
            .get_location(req::<GetLocationRequest>("reimu"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(loc.zone_id, "misty_lake");
    }

    #[tokio::test]
    async fn lake_to_sdm_completes_the_chapter_one_spine() {
        let svc = OverworldServiceImpl::default();
        for zone in ["misty_lake", "scarlet_devil_mansion"] {
            let mut r = TravelRequest {
                target_zone: zone.into(),
            }
            .into_request();
            r.extensions_mut().insert("marisa".to_string());
            let res = svc.travel(r).await.unwrap().into_inner();
            assert_eq!(res.zone_id, zone);
        }
    }

    /// #85: engaging a hub zone is rejected; engaging a PvE zone binds its
    /// scenario.
    #[tokio::test]
    async fn engage_binds_zone_scenario_and_hubs_reject() {
        let svc = OverworldServiceImpl::default();

        // Travel to the lake, then engage: scenario must be "misty_lake".
        let mut t = TravelRequest {
            target_zone: "misty_lake".into(),
        }
        .into_request();
        t.extensions_mut().insert("reimu".to_string());
        svc.travel(t).await.unwrap();

        let engaged = svc
            .engage_encounter(req::<EngageEncounterRequest>("reimu"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(engaged.scenario, "misty_lake");
        assert_eq!(engaged.zone_id, "misty_lake");

        // The shrine hub has no encounter.
        let mut r = ResolveEncounterRequest { victory: true }.into_request();
        r.extensions_mut().insert("reimu".to_string());
        svc.resolve_encounter(r).await.unwrap(); // victory: stays at lake? No — see below.

        let mut back = TravelRequest {
            target_zone: "hakurei_shrine".into(),
        }
        .into_request();
        back.extensions_mut().insert("reimu".to_string());
        svc.travel(back).await.unwrap();

        assert!(
            svc.engage_encounter(req::<EngageEncounterRequest>("reimu"))
                .await
                .is_err()
        );
    }

    /// #85 acceptance: win at the lake -> party remains at the lake; lose at
    /// the SDM -> party retreats to the shrine (non-lethal canon).
    #[tokio::test]
    async fn encounter_resolution_routes_party_win_stay_loss_shrine() {
        let svc = OverworldServiceImpl::default();

        // WIN branch: travel lake -> engage -> resolve victory -> still lake.
        let mut t = TravelRequest {
            target_zone: "misty_lake".into(),
        }
        .into_request();
        t.extensions_mut().insert("reimu".to_string());
        svc.travel(t).await.unwrap();

        let mut w = ResolveEncounterRequest { victory: true }.into_request();
        w.extensions_mut().insert("reimu".to_string());
        let res = svc.resolve_encounter(w).await.unwrap().into_inner();
        assert_eq!(res.zone_id, "misty_lake", "victory keeps the party local");

        // LOSS branch: travel SDM (via lake) -> resolve defeat -> shrine.
        let mut t2 = TravelRequest {
            target_zone: "misty_lake".into(),
        }
        .into_request();
        t2.extensions_mut().insert("marisa".to_string());
        svc.travel(t2).await.unwrap();
        let mut t3 = TravelRequest {
            target_zone: "scarlet_devil_mansion".into(),
        }
        .into_request();
        t3.extensions_mut().insert("marisa".to_string());
        svc.travel(t3).await.unwrap();

        let mut l = ResolveEncounterRequest { victory: false }.into_request();
        l.extensions_mut().insert("marisa".to_string());
        let res = svc.resolve_encounter(l).await.unwrap().into_inner();
        assert_eq!(
            res.zone_id, "hakurei_shrine",
            "defeat retreats across the barrier to the shrine"
        );
    }

    /// #87 acceptance: two subjects co-located at the shrine list identical
    /// occupants; travel moves a subject between rosters.
    #[tokio::test]
    async fn zone_roster_lists_colocated_and_tracks_travel() {
        let svc = OverworldServiceImpl::default();

        // Both subjects arrive at the shrine (querying the roster is what
        // establishes presence). Each materializes itself on first query.
        let _alice_first = svc
            .get_zone_roster(req::<GetZoneRosterRequest>("alice"))
            .await
            .unwrap()
            .into_inner();
        // Bob's query materializes Bob, so Alice's next query also sees him.
        let bob_sees = svc
            .get_zone_roster(req::<GetZoneRosterRequest>("bob"))
            .await
            .unwrap()
            .into_inner();
        let alice_sees = svc
            .get_zone_roster(req::<GetZoneRosterRequest>("alice"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(alice_sees.zone_id, "hakurei_shrine");
        assert_eq!(bob_sees.zone_id, "hakurei_shrine");
        assert_eq!(
            alice_sees.occupants, bob_sees.occupants,
            "co-located clients must see identical rosters"
        );
        assert!(alice_sees.occupants.contains(&"alice".to_string()));
        assert!(alice_sees.occupants.contains(&"bob".to_string()));

        // Bob travels to the lake: shrine roster loses him, lake roster has him.
        let mut t = TravelRequest {
            target_zone: "misty_lake".into(),
        }
        .into_request();
        t.extensions_mut().insert("bob".to_string());
        svc.travel(t).await.unwrap();

        let shrine = svc
            .get_zone_roster(req::<GetZoneRosterRequest>("alice"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(shrine.zone_id, "hakurei_shrine");
        assert_eq!(
            shrine.occupants,
            vec!["alice".to_string()],
            "bob left the shrine"
        );

        let lake = svc
            .get_zone_roster(req::<GetZoneRosterRequest>("bob"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(lake.zone_id, "misty_lake");
        assert_eq!(
            lake.occupants,
            vec!["bob".to_string()],
            "bob is alone at the lake"
        );
    }
}
