//! Entity ownership registry (issue #15).
//!
//! Replaces the faction-based AI gate (`ai_controlled(faction) == MOUNTAIN`)
//! with a first-class mapping from an in-world `EntityId` to its `Owner`:
//! either the server-side AI, or a verified session subject (`sub` from the
//! OIDC token). This is the data structure that converts the demo into a
//! multiplayer game — `SelectCharacter` (issue #20) rebinds player entities to
//! a real subject, and `Apply` authorization (issue #20) rejects commands whose
//! `caster`/`actor` is not owned by the caller.

use std::collections::HashMap;

use crate::world::types::{EntityId, FactionId};

/// Who controls a given entity.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, kameo::Reply)]
pub enum Owner {
    /// Driven by the server-side AI policy (issue #12 driver).
    Ai,
    /// Controlled by a verified session subject (`sub` claim from OIDC).
    /// The dev-mode subject is `"dev"` (see `auth::DEV_SUBJECT`).
    Subject(String),
}

/// Maps each entity to its owner. Cheap, cloneable, and owned by the
/// `WorldActor` so the sim `World` stays identity-free (ADR-002).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct OwnershipRegistry {
    owners: HashMap<EntityId, Owner>,
}

impl OwnershipRegistry {
    /// Bind `entity` to `owner`.
    pub fn set(&mut self, entity: EntityId, owner: Owner) {
        self.owners.insert(entity, owner);
    }

    /// The owner of `entity`, or `Owner::Ai` when unbound (safe default: an
    /// unowned entity is driven by the AI rather than left uncontrolled).
    pub fn owner_of(&self, entity: EntityId) -> Owner {
        self.owners.get(&entity).cloned().unwrap_or(Owner::Ai)
    }

    /// Whether `entity` is AI-controlled.
    pub fn is_ai(&self, entity: EntityId) -> bool {
        self.owner_of(entity) == Owner::Ai
    }

    /// Whether `entity` is owned by `subject`.
    pub fn is_owned_by(&self, entity: EntityId, subject: &str) -> bool {
        self.owner_of(entity) == Owner::Subject(subject.to_string())
    }
}

/// Seed the registry for a fresh 2v2: Mountain entities are AI; player-entity
/// factions (Hakurei/Forest) bind to the dev subject until a real session
/// selects them (issue #20).
pub(crate) fn seed_registry(
    entities: &[(EntityId, FactionId)],
    ai_faction: FactionId,
) -> OwnershipRegistry {
    let mut reg = OwnershipRegistry::default();
    for &(entity, faction) in entities {
        if faction == ai_faction {
            reg.set(entity, Owner::Ai);
        } else {
            reg.set(entity, Owner::Subject("dev".to_string()));
        }
    }
    reg
}
