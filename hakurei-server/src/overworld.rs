//! OverworldService: server-authoritative zone positions (#78 slice 1, #83).
//!
//! The overworld is NOT the tactical sim (world-map.md): travel is a cheap
//! state change keyed by authenticated subject. Adjacency comes from
//! `hakurei-content::ZONES`, so adding a region never touches this file.
//! Positions are in-memory; persistence is #90's concern.

use std::collections::HashMap;
use std::sync::Mutex;

use tonic::service::interceptor::{InterceptedService, Interceptor};
use tonic::{Request, Response, Status};

use crate::auth;
use crate::world::overworld_service_server::OverworldService;
use crate::world::{
    GetLocationRequest, GetLocationResponse, TravelRequest, TravelResponse,
};
use hakurei_content::{find_zone, ZONE_SHRINE};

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

    /// Current zone for a subject, defaulting to the login hub without
    /// materializing a row (read-only visitors stay lazy).
    fn location_of(&self, positions: &HashMap<String, String>, subject: &str) -> String {
        positions
            .get(subject)
            .cloned()
            .unwrap_or_else(|| LOGIN_ZONE.to_string())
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
        let zone = find_zone(&target).ok_or_else(|| {
            Status::invalid_argument(format!("unknown zone {target:?}"))
        })?;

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
}
