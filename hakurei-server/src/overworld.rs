//! OverworldService: server-authoritative zone positions (#78 slice 1, #83).
//!
//! The overworld is NOT the tactical sim (world-map.md): travel is a cheap
//! state change keyed by authenticated subject. Adjacency comes from
//! `hakurei-content::ZONES`, so adding a region never touches this file.
//! Positions are in-memory; persistence is #90's concern.

use std::collections::HashMap;
use std::sync::Mutex;

use tonic::service::interceptor::InterceptedService;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::world::overworld_service_server::OverworldService;
use crate::world::{
    EngageEncounterRequest, EngageEncounterResponse, GetLocationRequest, GetLocationResponse,
    GetZoneRosterRequest, GetZoneRosterResponse, ResolveEncounterRequest, ResolveEncounterResponse,
    TravelRequest, TravelResponse,
};
use hakurei_content::{ZONE_SHRINE, find_zone};

/// Login/return point (lore §6: crossing the barrier).
pub const LOGIN_ZONE: &str = ZONE_SHRINE;

#[derive(Clone, Default)]
pub struct OverworldServiceImpl {
    /// subject -> current zone id. Mutex over HashMap: positions mutate on
    /// every Travel but never block the battle actor.
    positions: std::sync::Arc<Mutex<HashMap<String, String>>>,
}

impl OverworldServiceImpl {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build with a shared positions map so the lobby can seed battles from
    /// the zone the player is standing in.
    pub fn with_shared_positions(
        positions: std::sync::Arc<Mutex<HashMap<String, String>>>,
    ) -> Self {
        Self { positions }
    }

    /// Current zone for a subject, defaulting to the login hub without
    /// materializing a row (read-only visitors stay lazy).
    fn location_of(&self, positions: &HashMap<String, String>, subject: &str) -> String {
        positions
            .get(subject)
            .cloned()
            .unwrap_or_else(|| LOGIN_ZONE.to_string())
    }

    /// Zone a subject currently occupies (for battle seeding).
    pub fn zone_of(&self, subject: &str) -> String {
        let positions = self.positions.lock().unwrap();
        self.location_of(&positions, subject)
    }
}

#[async_trait::async_trait]
impl OverworldService for OverworldServiceImpl {
    async fn get_location(
        &self,
        request: Request<GetLocationRequest>,
    ) -> Result<Response<GetLocationResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let positions = self.positions.lock().unwrap();
        Ok(Response::new(GetLocationResponse {
            zone_id: self.location_of(&positions, &subject),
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

        let mut positions = self.positions.lock().unwrap();
        let current = self.location_of(&positions, &subject);

        // Adjacency-only travel (no teleport; Yukari cards may grant
        // exceptions later). The login hub counts as adjacent-to-nothing
        // special case handled by the graph itself.
        let here = find_zone(&current)
            .ok_or_else(|| Status::internal(format!("subject in unknown zone {current:?}")))?;
        if !here.links.contains(&zone.id) {
            return Err(Status::failed_precondition(format!(
                "{:?} is not adjacent to {:?}",
                here.id, zone.id
            )));
        }

        positions.insert(subject, zone.id.to_string());
        Ok(Response::new(TravelResponse {
            zone_id: zone.id.to_string(),
        }))
    }

    async fn engage_encounter(
        &self,
        request: Request<EngageEncounterRequest>,
    ) -> Result<Response<EngageEncounterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let positions = self.positions.lock().unwrap();
        let current = self.location_of(&positions, &subject);
        let zone = find_zone(&current)
            .ok_or_else(|| Status::internal(format!("subject in unknown zone {current:?}")))?;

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
        let victory = request.into_inner().victory;

        let mut positions = self.positions.lock().unwrap();
        let current = self.location_of(&positions, &subject);

        // Non-lethal canon (#85): defeat is a retreat across the barrier —
        // the party wakes at the shrine. Victory keeps them where they fought.
        let home = if victory {
            current
        } else {
            LOGIN_ZONE.to_string()
        };
        positions.insert(subject, home.clone());

        Ok(Response::new(ResolveEncounterResponse { zone_id: home }))
    }

    async fn get_zone_roster(
        &self,
        request: Request<GetZoneRosterRequest>,
    ) -> Result<Response<GetZoneRosterResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let mut positions = self.positions.lock().unwrap();
        let here = self.location_of(&positions, &subject);

        // The caller is present at `here` by definition — materialize them so
        // a brand-new subject still shows up in their own zone's roster
        // (presence is established by querying it; no separate "login" call).
        positions.insert(subject, here.clone());

        // Everyone co-located with the caller — including the caller — sorted
        // so two clients polling the same zone render identical rosters.
        let mut occupants: Vec<String> = positions
            .iter()
            .filter(|(_, z)| z.as_str() == here)
            .map(|(s, _)| s.clone())
            .collect();
        occupants.sort();
        occupants.dedup();

        Ok(Response::new(GetZoneRosterResponse {
            zone_id: here,
            occupants,
        }))
    }
}

/// Wire the service into the server's ServePair. `OverworldServiceServerWrap`
/// is a type alias keeping the intercepted server type nameable in bootstrap.
pub type OverworldServiceServerWrap =
    crate::world::overworld_service_server::OverworldServiceServer<OverworldServiceImpl>;

pub fn build(
    service: OverworldServiceImpl,
    interceptor: crate::bootstrap::AuthInterceptor,
) -> InterceptedService<OverworldServiceServerWrap, crate::bootstrap::AuthInterceptor> {
    tonic::service::interceptor::InterceptedService::new(
        crate::world::overworld_service_server::OverworldServiceServer::new(service),
        interceptor,
    )
}

/// #211: like [`build`], but with explicit message-size bounds set on the
/// generated server before interceptor wrapping.
pub fn build_bounded(
    service: OverworldServiceImpl,
    interceptor: crate::bootstrap::AuthInterceptor,
    decode: usize,
    encode: usize,
) -> InterceptedService<OverworldServiceServerWrap, crate::bootstrap::AuthInterceptor> {
    tonic::service::interceptor::InterceptedService::new(
        crate::world::overworld_service_server::OverworldServiceServer::new(service)
            .max_decoding_message_size(decode)
            .max_encoding_message_size(encode),
        interceptor,
    )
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
        let svc = OverworldServiceImpl::new();
        let res = svc
            .get_location(req::<GetLocationRequest>("reimu"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(res.zone_id, "hakurei_shrine");
    }

    #[tokio::test]
    async fn unknown_zone_rejected() {
        let svc = OverworldServiceImpl::new();
        let mut r = TravelRequest {
            target_zone: "the_moon".into(),
        }
        .into_request();
        r.extensions_mut().insert("reimu".to_string());
        assert!(svc.travel(r).await.is_err());
    }

    #[tokio::test]
    async fn non_adjacent_travel_rejected_adjacent_accepted() {
        let svc = OverworldServiceImpl::new();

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
        let svc = OverworldServiceImpl::new();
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
        let svc = OverworldServiceImpl::new();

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
        let svc = OverworldServiceImpl::new();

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
        let svc = OverworldServiceImpl::new();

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
