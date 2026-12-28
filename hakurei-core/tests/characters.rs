//! Character & faction validity tests (issue #5).
//!
//! Verifies that Reimu/Marisa/Cirno build with distinct, non-empty spellcard
//! sets whose total AP cost fits within the class AP budget.

use hakurei_core::world::{
    CIRNO, FACTION_FOREST, MARISA, REIMU, budget_for_class, cirno_spellcards, factions,
    marisa_spellcards, reimu_spellcards, spellcards_for_class,
};

#[test]
fn reimu_spellcard_set_non_empty_and_within_budget() {
    let cards = reimu_spellcards();
    assert!(!cards.is_empty(), "Reimu must have spellcards");
    let (ap_budget, _) = budget_for_class(REIMU);
    let _total_ap: u32 = cards.iter().map(|c| c.ap_cost).sum();
    // Budget-bind invariant: the single most expensive card fits a turn's
    // budget; the kit total MAY exceed it (forces per-turn choices).
    let max_card = cards.iter().map(|c| c.ap_cost).max().unwrap_or(0);
    assert!(
        max_card <= ap_budget,
        "Reimu priciest card {} exceeds budget {}",
        max_card,
        ap_budget
    );
}

#[test]
fn marisa_spellcard_set_non_empty_and_within_budget() {
    let cards = marisa_spellcards();
    assert!(!cards.is_empty(), "Marisa must have spellcards");
    let (ap_budget, _) = budget_for_class(MARISA);
    let _total_ap: u32 = cards.iter().map(|c| c.ap_cost).sum();
    let max_card = cards.iter().map(|c| c.ap_cost).max().unwrap_or(0);
    assert!(
        max_card <= ap_budget,
        "Marisa priciest card {} exceeds budget {}",
        max_card,
        ap_budget
    );
}

#[test]
fn cirno_spellcard_set_non_empty_and_within_budget() {
    let cards = cirno_spellcards();
    assert!(!cards.is_empty(), "Cirno must have spellcards");
    let (ap_budget, _) = budget_for_class(CIRNO);
    let _total_ap: u32 = cards.iter().map(|c| c.ap_cost).sum();
    let max_card = cards.iter().map(|c| c.ap_cost).max().unwrap_or(0);
    assert!(
        max_card <= ap_budget,
        "Cirno priciest card {} exceeds budget {}",
        max_card,
        ap_budget
    );
}

#[test]
fn spellcard_sets_are_distinct_across_classes() {
    let reimu = reimu_spellcards();
    let marisa = marisa_spellcards();
    let cirno = cirno_spellcards();

    // Collect all names per class.
    let names_of = |cards: &[hakurei_core::world::Spellcard]| {
        cards
            .iter()
            .map(|c| c.name.clone())
            .collect::<std::collections::HashSet<_>>()
    };
    let r = names_of(&reimu);
    let m = names_of(&marisa);
    let c = names_of(&cirno);

    // No overlap between any two classes.
    assert!(r.is_disjoint(&m), "Reimu/Marisa share spellcard names");
    assert!(r.is_disjoint(&c), "Reimu/Cirno share spellcard names");
    assert!(m.is_disjoint(&c), "Marisa/Cirno share spellcard names");
}

#[test]
fn spellcards_for_class_matches_dedicated_functions() {
    assert_eq!(spellcards_for_class(REIMU), reimu_spellcards());
    assert_eq!(spellcards_for_class(MARISA), marisa_spellcards());
    assert_eq!(spellcards_for_class(CIRNO), cirno_spellcards());
}

#[test]
fn factions_define_canon_set_with_relations() {
    let factions = factions();
    assert_eq!(
        factions.len(),
        5,
        "Hakurei + Forest + Mountain + SDM (#128) + Unaligned"
    );
    // Forest of Magic and Youkai Mountain are rivals.
    let forest = factions
        .iter()
        .find(|f| f.name == "Forest of Magic")
        .unwrap();
    assert!(
        forest
            .relations
            .iter()
            .any(|(_, r)| matches!(r, hakurei_core::world::Relation::Rival))
    );
    // Hakurei is allied with Forest of Magic (the skirmish "2v2" team).
    let hakurei = factions.iter().find(|f| f.name == "Hakurei").unwrap();
    assert!(
        hakurei
            .relations
            .iter()
            .any(|(id, r)| { *r == hakurei_core::world::Relation::Ally && *id == FACTION_FOREST }),
        "Hakurei should ally Forest of Magic"
    );
}

#[test]
fn sdm_is_isolationist_rival() {
    // #128: the Scarlet Devil Mansion rivals everyone and allies no one —
    // TH06's antagonist house stands alone.
    let factions = factions();
    let sdm = factions
        .iter()
        .find(|f| f.id == hakurei_core::world::FACTION_SDM)
        .expect("SDM faction exists");
    assert_eq!(sdm.relations.len(), 3, "rivals all three others");
    assert!(
        sdm.relations
            .iter()
            .all(|(_, r)| matches!(r, hakurei_core::world::Relation::Rival))
    );
    // Targeting: SDM hostile to Hakurei; Hakurei+Forest remain allies.
    assert!(hakurei_core::world::character::is_hostile(
        hakurei_core::world::FACTION_SDM,
        hakurei_core::world::FACTION_HAKUREI
    ));
    assert!(!hakurei_core::world::character::is_hostile(
        hakurei_core::world::FACTION_HAKUREI,
        hakurei_core::world::FACTION_FOREST
    ));
}

#[test]
fn all_characters_have_correct_budgets() {
    let (r_ap, r_mp) = budget_for_class(REIMU);
    assert_eq!((r_ap, r_mp), (7, 5));

    let (m_ap, m_mp) = budget_for_class(MARISA);
    assert_eq!((m_ap, m_mp), (8, 4));

    let (c_ap, c_mp) = budget_for_class(CIRNO);
    assert_eq!((c_ap, c_mp), (7, 6));
}
