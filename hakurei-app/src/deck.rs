//! #401 (UI half): deck-declaration logic for the character-select picker.
//!
//! "Spellcard rules": before the duel the player declares their deck —
//! exactly `tier_card_cap` cards from their class table, every card visible,
//! the cap named. Pure functions only (no Bevy) so the rules are unit-tested
//! without a renderer; the server re-validates the wire declaration
//! (`resolve_declared_kit`, landed in PR #402) and answers InvalidArgument
//! naming the full class kit on any mismatch.

use hakurei_core::progression::{kit_tier_for_level, tier_card_cap};
use hakurei_core::world::character::{spellcards_for_class, Spellcard};

/// A declared deck ready for the `SelectCharacter` join handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckChoice {
    pub class: u32,
    pub declared_cards: Vec<String>,
}

/// The card cap the player's level gates (mirrors the server's sheet spawn).
pub fn cap_for_level(class: u32, level: u32) -> usize {
    tier_card_cap(class, kit_tier_for_level(level))
}

/// Default declaration: the first `cap` cards in class-table order — the
/// same fill the server's legacy path performs, so "just confirm" always
/// produces a deck the server accepts.
pub fn default_declaration(class: u32, level: u32) -> Vec<String> {
    let cap = cap_for_level(class, level);
    spellcards_for_class(class)
        .into_iter()
        .take(cap)
        .map(|c| c.name.to_string())
        .collect()
}

/// Client-side mirror of the server's declaration rules. Returns the
/// normalized declaration (class-table order, whatever the click order was)
/// or a human-readable reason the confirm button stays disabled.
pub fn validate_declaration(
    class: u32,
    level: u32,
    chosen: &[String],
) -> Result<DeckChoice, String> {
    let table: Vec<Spellcard> = spellcards_for_class(class);
    let cap = cap_for_level(class, level);
    if chosen.len() != cap {
        return Err(format!(
            "spellcard rules: declare exactly {cap} of {} cards ({} chosen)",
            table.len(),
            chosen.len()
        ));
    }
    let mut seen = Vec::with_capacity(chosen.len());
    for name in chosen {
        if !table.iter().any(|c| &c.name == name) {
            return Err(format!("{name} is not in this class's spellcard table"));
        }
        if seen.contains(name) {
            return Err(format!("{name} is declared twice"));
        }
        seen.push(name.clone());
    }
    // Table-order invariant (#402): apply_spell_points keys builds by kit
    // card index, so the declaration must be re-ordered into table order —
    // click order never re-maps a saved build.
    let mut declared = Vec::with_capacity(cap);
    for card in &table {
        if seen.contains(&card.name.to_string()) {
            declared.push(card.name.to_string());
        }
    }
    Ok(DeckChoice {
        class,
        declared_cards: declared,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hakurei_core::world::{MARISA, REIMU};

    #[test]
    fn cap_tracks_level_tiers() {
        let table_len = spellcards_for_class(REIMU).len();
        assert_eq!(cap_for_level(REIMU, 1), 1);
        assert_eq!(cap_for_level(REIMU, 3), 2);
        assert_eq!(cap_for_level(REIMU, 5), table_len.min(3));
        // Marisa's table may differ in length; the rule is width-capped, not fixed.
        assert_eq!(
            cap_for_level(MARISA, 5),
            spellcards_for_class(MARISA).len().min(3)
        );
    }

    #[test]
    fn default_declaration_is_the_legacy_table_order_fill() {
        let declared = default_declaration(REIMU, 5);
        assert_eq!(declared.len(), 3);
        let table = spellcards_for_class(REIMU);
        assert_eq!(declared[0], table[0].name);
        assert_eq!(declared[1], table[1].name);
        assert_eq!(declared[2], table[2].name);
        // Level 1 player: first card only.
        let l1 = default_declaration(REIMU, 1);
        assert_eq!(l1, vec![table[0].name.to_string()]);
    }

    #[test]
    fn validate_accepts_a_full_cap_selection_and_normalizes_order() {
        let table = spellcards_for_class(REIMU);
        // Click order scrambled: pick table[2] before table[0].
        let chosen = vec![
            table[2].name.to_string(),
            table[0].name.to_string(),
            table[1].name.to_string(),
        ];
        let deck = validate_declaration(REIMU, 5, &chosen).expect("valid 3-of-4");
        assert_eq!(deck.class, REIMU);
        assert_eq!(
            deck.declared_cards,
            vec![
                table[0].name.to_string(),
                table[1].name.to_string(),
                table[2].name.to_string()
            ],
            "declaration is re-materialized in class-table order"
        );
    }

    #[test]
    fn validate_rejects_wrong_count_foreign_card_and_dupes() {
        let table = spellcards_for_class(REIMU);
        let one = vec![table[0].name.to_string()];
        let err = validate_declaration(REIMU, 5, &one).unwrap_err();
        assert!(err.contains("exactly 3"), "wrong count: {err}");

        let foreign = vec![
            "Master Spark".to_string(),
            table[0].name.to_string(),
            table[1].name.to_string(),
        ];
        let err = validate_declaration(REIMU, 5, &foreign).unwrap_err();
        assert!(err.contains("Master Spark"), "foreign card: {err}");

        let dup = vec![
            table[0].name.to_string(),
            table[0].name.to_string(),
            table[1].name.to_string(),
        ];
        let err = validate_declaration(REIMU, 5, &dup).unwrap_err();
        assert!(err.contains("twice"), "duplicate: {err}");
    }

    #[test]
    fn validate_at_lower_tiers_requires_the_tier_cap() {
        let table = spellcards_for_class(REIMU);
        // Level 1: cap 1 — two cards is a rejection even though both are legal.
        let two = vec![table[0].name.to_string(), table[1].name.to_string()];
        assert!(validate_declaration(REIMU, 1, &two).is_err());
        assert!(validate_declaration(REIMU, 1, &two[..1].to_vec()).is_ok());
    }
}
