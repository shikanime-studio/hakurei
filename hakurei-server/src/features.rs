//! The features that can be switched off while the game runs, for everybody or
//! for some players (ADR-0016).
//!
//! A feature is a value of `Feature` in `world.proto`, and its flag has the same
//! name: `FEATURE_SHARED_DUELS` is `shared-duels`. Switching one off stops what is
//! new. Reading, and the ways out of what has begun, stay open, and nobody loses
//! what they have.

use hakurei_gameserver::flags::Flags;
use tonic::{Request, Response, Status};

use crate::auth;
use crate::world::feature_service_server::FeatureService;
use crate::world::{Feature, GetFeaturesRequest, GetFeaturesResponse};

/// Knows which features are on. The default has all of them on.
#[derive(Clone, Default)]
pub struct Features(Flags);

impl Features {
    pub fn new(flags: Flags) -> Self {
        Self(flags)
    }

    pub async fn is_on(&self, feature: Feature, subject: &str) -> bool {
        self.0.is_on(&feature.key(), subject).await
    }

    /// Refuse a request while its feature is off.
    pub async fn require(&self, feature: Feature, subject: &str) -> Result<(), Status> {
        if self.is_on(feature, subject).await {
            return Ok(());
        }
        let why = format!("switched off for now: {}", feature.title());
        Err(Status::failed_precondition(why))
    }
}

#[derive(Clone)]
pub struct FeatureServiceImpl {
    pub features: Features,
}

#[async_trait::async_trait]
impl FeatureService for FeatureServiceImpl {
    async fn get_features(
        &self,
        request: Request<GetFeaturesRequest>,
    ) -> Result<Response<GetFeaturesResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let mut answer = GetFeaturesResponse {
            content_version: hakurei_content::catalog().version().to_owned(),
            ..Default::default()
        };
        for feature in Feature::all() {
            if !self.features.is_on(feature, &subject).await {
                answer.off.push(feature.into());
            }
        }
        Ok(Response::new(answer))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The file is what operators edit, so it must name every switch.
    #[test]
    fn the_shipped_flags_are_all_features_switched_on() {
        let file = include_str!("../../manifests/base/flags.json");
        let file: serde_json::Value = serde_json::from_str(file).unwrap();
        let flags = file["flags"].as_object().unwrap();
        let named: BTreeSet<_> = flags.keys().cloned().collect();
        assert_eq!(named, Feature::all().map(Feature::key).collect());
        for (key, flag) in flags {
            assert_eq!(flag["state"], "ENABLED", "{key}");
            assert_eq!(flag["defaultVariant"], "on", "{key}");
            assert_eq!(flag["variants"]["on"], true, "{key}");
            assert_eq!(flag["variants"]["off"], false, "{key}");
        }
    }
}
