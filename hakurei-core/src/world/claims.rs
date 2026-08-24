//! Multi-subject entity claims (#102 slice 1): several humans share one
//! battle, each holding a disjoint roster.
//!
//! Extends the ownership registry (issue #15) with claim semantics:
//! `claim` binds an *unbound-or-AI* entity to a subject; binding over
//! another subject's entity fails. `release` frees entities on leave so a
//! second client can pick them up; reconnect re-claims cleanly.

use std::collections::HashMap;

use crate::world::types::EntityId;

/// Who controls a given entity (re-exported shape from `Owner`, kept local to
/// avoid widening the public API).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    Free,
    Held(String),
}

/// Claims ledger for one battle instance. Cheap, cloneable, owned beside the
/// `OwnershipRegistry` (which keeps answering AI/owner queries unchanged).
#[derive(Debug, Clone, Default)]
pub struct ClaimLedger {
    claims: HashMap<EntityId, String>,
}

impl ClaimLedger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bind `entity` to `subject`. Fails if another subject already holds it;
    /// re-claim by the same subject is idempotent (reconnect path).
    pub fn claim(&mut self, entity: EntityId, subject: &str) -> Result<(), ClaimError> {
        match self.claims.get(&entity) {
            Some(holder) if holder != subject => Err(ClaimError::HeldBy(holder.clone())),
            Some(_) => Ok(()),
            None => {
                self.claims.insert(entity, subject.to_string());
                Ok(())
            }
        }
    }

    /// Release every entity held by `subject` (disconnect/leave). Returns the
    /// freed ids in ascending order.
    pub fn release_subject(&mut self, subject: &str) -> Vec<EntityId> {
        let mut freed: Vec<EntityId> = self
            .claims
            .iter()
            .filter(|(_, s)| s.as_str() == subject)
            .map(|(e, _)| *e)
            .collect();
        freed.sort_unstable();
        for e in &freed {
            self.claims.remove(e);
        }
        freed
    }

    /// Release one entity explicitly.
    pub fn release_entity(&mut self, entity: EntityId) -> bool {
        self.claims.remove(&entity).is_some()
    }

    /// The current claim state of an entity.
    pub fn state_of(&self, entity: EntityId) -> Claim {
        match self.claims.get(&entity) {
            Some(s) => Claim::Held(s.clone()),
            None => Claim::Free,
        }
    }

    /// Entities currently held by `subject`.
    pub fn roster_of(&self, subject: &str) -> Vec<EntityId> {
        let mut roster: Vec<EntityId> = self
            .claims
            .iter()
            .filter(|(_, s)| s.as_str() == subject)
            .map(|(e, _)| *e)
            .collect();
        roster.sort_unstable();
        roster
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimError {
    /// Another subject holds this entity.
    HeldBy(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_subjects_claim_disjoint_rosters() {
        let mut l = ClaimLedger::new();
        assert!(l.claim(0, "alice").is_ok());
        assert!(l.claim(1, "alice").is_ok());
        assert!(l.claim(2, "bob").is_ok());
        assert_eq!(l.roster_of("alice"), vec![0, 1]);
        assert_eq!(l.roster_of("bob"), vec![2]);
    }

    #[test]
    fn double_claim_by_other_rejected() {
        let mut l = ClaimLedger::new();
        l.claim(0, "alice").unwrap();
        assert_eq!(l.claim(0, "bob"), Err(ClaimError::HeldBy("alice".into())));
    }

    #[test]
    fn reclaim_by_same_subject_idempotent() {
        let mut l = ClaimLedger::new();
        l.claim(3, "alice").unwrap();
        assert!(l.claim(3, "alice").is_ok(), "reconnect must not fail");
        assert_eq!(l.roster_of("alice"), vec![3]);
    }

    #[test]
    fn release_frees_pool_for_second_client() {
        let mut l = ClaimLedger::new();
        l.claim(0, "alice").unwrap();
        l.claim(1, "alice").unwrap();
        let freed = l.release_subject("alice");
        assert_eq!(freed, vec![0, 1]);
        // Bob can now take them.
        assert!(l.claim(0, "bob").is_ok());
        assert_eq!(l.state_of(1), Claim::Free);
    }
}
