//! #401 (UI half): deck-declaration logic for the character-select picker.
//!
//! "Spellcard rules": before the duel the player declares their deck —
//! exactly `tier_card_cap` cards from their class table, every card visible,
//! the cap named. Pure functions only (no Bevy) so the rules are unit-tested
//! without a renderer; the server re-validates the wire declaration
//! (`resolve_declared_kit`, landed in PR #402) and answers InvalidArgument
//! naming the full class kit on any mismatch.

use std::collections::HashMap;

use hakurei_core::progression::{
    apply_spell_points, kit_tier_for_level, resolve_declared_kit, spell_point_allowance,
    tier_card_cap,
};
use hakurei_core::world::character::{
    SpellEffect, Spellcard, spellcard_flavor, spellcards_for_class,
};
use hakurei_core::world::grid::AoeShape;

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

/// Plain-language label for a spell effect (card faces, battle hand).
pub(crate) fn effect_label(e: &SpellEffect) -> String {
    match e {
        SpellEffect::Damage(n) => format!("{n} damage"),
        SpellEffect::Freeze => "freeze — skip a turn".to_string(),
        SpellEffect::Drain(n) => format!("{n} damage, heal half"),
        SpellEffect::Push(n) => format!("push {n} cells away"),
        SpellEffect::Pull(n) => format!("pull {n} cells closer"),
        SpellEffect::Glyph { damage, duration } => {
            format!("{damage} dmg/turn for {duration} turns")
        }
    }
}

/// Plain-language label for an AoE shape.
pub(crate) fn aoe_label(a: &AoeShape) -> String {
    match a {
        AoeShape::Single => "single cell".to_string(),
        AoeShape::Cross => "+ 4 adjacent cells".to_string(),
        AoeShape::Radius(1) => "3x3 area".to_string(),
        AoeShape::Radius(n) => format!("{n}-cell radius"),
        AoeShape::Beam(n) => format!("{n}-cell beam"),
    }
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

// ---------- #317 (boxes 1-2): the spell-point build editor ----------

/// Per-card investment cap. 4 points trips the progressive AP tax (+1),
/// the 5-point cap costs +2; Freeze is tax-EXEMPT (its lock is pinned by
/// the #63 chain-lock invariant — a taxed no-op is a pure trap, #316).
pub const POINT_CAP: u32 = 5;

/// Clamp a +/- step on a named card's invested points. Zero investment
/// removes the entry so an empty build stays an empty map on the wire.
pub fn step_points(points: &mut HashMap<String, u32>, name: &str, delta: i32) {
    let cur = points.get(name).copied().unwrap_or(0);
    let next = (cur as i32 + delta).clamp(0, POINT_CAP as i32) as u32;
    if next == 0 {
        points.remove(name);
    } else {
        points.insert(name.to_string(), next);
    }
}

/// The AP tax a card's current investment buys (it33 panel: +1 AP at 4
/// points, +2 at the cap; Freeze exempt). Pure so the HUD can preview it
/// before confirm.
pub fn ap_tax(card: &Spellcard, pts: u32) -> u32 {
    if pts >= 4 && !matches!(card.effect, SpellEffect::Freeze) {
        if pts >= 5 { 2 } else { 1 }
    } else {
        0
    }
}

/// The EFFECTIVE kit the server will spawn for this declaration + build,
/// computed with the same core functions the server runs at join
/// (`resolve_declared_kit` + `apply_spell_points`) so what the player sees
/// before confirm is exactly what spawns. The name-keyed UI draft is
/// translated into the index-keyed wire build here — indices follow the
/// class-table order the declaration normalizes to (the #402 invariant),
/// so click order never re-maps a saved build.
pub fn effective_kit(
    class: u32,
    level: u32,
    chosen: &[String],
    points: &HashMap<String, u32>,
) -> Result<Vec<Spellcard>, String> {
    let deck = validate_declaration(class, level, chosen)?;
    let tier = kit_tier_for_level(level);
    let kit = resolve_declared_kit(class, tier, &deck.declared_cards)
        .map_err(|e| format!("spellcard rules: {e}"))?;
    let build = index_build(&deck, level, points)?;
    Ok(apply_spell_points(kit, &build).spellcards)
}

/// The index-keyed wire build for a validated declaration + draft — the
/// exact translation `effective_kit` performs, so the HUD cannot send
/// something it did not preview.
pub fn wire_build(
    class: u32,
    level: u32,
    chosen: &[String],
    points: &HashMap<String, u32>,
) -> Result<HashMap<u32, u32>, String> {
    let deck = validate_declaration(class, level, chosen)?;
    index_build(&deck, level, points)
}

/// Name-keyed UI draft -> index-keyed wire build over a validated
/// declaration (class-table order).
fn index_build(
    deck: &DeckChoice,
    level: u32,
    points: &HashMap<String, u32>,
) -> Result<HashMap<u32, u32>, String> {
    let mut build = HashMap::new();
    for (idx, name) in deck.declared_cards.iter().enumerate() {
        if let Some(pts) = points.get(name) {
            if *pts > POINT_CAP {
                return Err(format!("{name}: investment capped at {POINT_CAP} points"));
            }
            build.insert(idx as u32, *pts);
        }
    }
    let (spent, allowance) = (build.values().sum::<u32>(), spell_point_allowance(level));
    if spent > allowance {
        return Err(format!(
            "{spent} spell points spent, level {level} has {allowance}"
        ));
    }
    Ok(build)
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

    #[test]
    fn step_points_clamps_to_the_cap_and_drops_zero_entries() {
        let mut pts = HashMap::new();
        for _ in 0..7 {
            step_points(&mut pts, "Dream Seal", 1);
        }
        assert_eq!(pts.get("Dream Seal"), Some(&POINT_CAP), "clamped at 5");
        for _ in 0..POINT_CAP {
            step_points(&mut pts, "Dream Seal", -1);
        }
        assert!(
            !pts.contains_key("Dream Seal"),
            "zero investment removes the entry"
        );
        step_points(&mut pts, "Dream Seal", -3);
        assert!(
            !pts.contains_key("Dream Seal"),
            "floor at zero, never negative"
        );
    }

    #[test]
    fn effective_kit_matches_the_server_arithmetic() {
        let table = spellcards_for_class(REIMU);
        // Level 10 has the 9 points this build spends.
        let chosen: Vec<String> = table.iter().take(3).map(|c| c.name.to_string()).collect();
        let mut pts = HashMap::new();
        pts.insert(table[0].name.to_string(), 5); // Dream Seal: Damage(10) -> +5
        pts.insert(table[2].name.to_string(), 4); // Evil-Expelling: Damage(12) -> +4
        let eff = effective_kit(REIMU, 10, &chosen, &pts).expect("valid deck+build");
        assert_eq!(eff.len(), 3);
        // 10 * 7 * 5 / 100 = 3 -> floor rule lifts to +5 flat; AP 3 + cap tax 2.
        assert_eq!(
            eff[0].effect,
            SpellEffect::Damage(15),
            "+7%/pt floors at +1/pt"
        );
        assert_eq!(eff[0].ap_cost, 5, "cap tax is +2 AP");
        // 12 * 7 * 4 / 100 = 3 -> +4 flat; AP 3 + 4-pt tax 1.
        assert_eq!(eff[2].effect, SpellEffect::Damage(16));
        assert_eq!(eff[2].ap_cost, 4);
        // Uninvested middle card untouched.
        assert_eq!(eff[1].ap_cost, table[1].ap_cost);
    }

    #[test]
    fn effective_kit_rounds_push_cells_up_and_exempts_freeze_from_tax() {
        let table = spellcards_for_class(REIMU);
        let mut chosen: Vec<String> = table.iter().take(3).map(|c| c.name.to_string()).collect();
        chosen[2] = table[3].name.to_string(); // swap in the Push card
        let mut pts = HashMap::new();
        pts.insert(table[3].name.to_string(), 1); // Push(2) + ceil(1/2) = 3 cells
        let eff = effective_kit(REIMU, 5, &chosen, &pts).expect("valid deck+build");
        assert_eq!(
            eff[2].effect,
            SpellEffect::Push(3),
            "+1 cell per 2 points, rounded UP"
        );
        assert_eq!(
            eff[2].ap_cost, table[3].ap_cost,
            "1 point is below the tax band"
        );

        // Freeze (Cirno): points change nothing, and 5 points buy NO tax.
        let cirno = spellcards_for_class(hakurei_core::world::CIRNO);
        assert_eq!(cirno[0].effect, SpellEffect::Freeze);
        let chosen_c: Vec<String> = cirno.iter().take(3).map(|c| c.name.to_string()).collect();
        let mut pts_c = HashMap::new();
        pts_c.insert(cirno[0].name.to_string(), 5);
        let eff_c = effective_kit(hakurei_core::world::CIRNO, 6, &chosen_c, &pts_c)
            .expect("valid deck+build");
        assert_eq!(
            eff_c[0].effect,
            SpellEffect::Freeze,
            "Freeze is not scalable"
        );
        assert_eq!(eff_c[0].ap_cost, 3, "Freeze is TAX-EXEMPT (#316)");
    }

    #[test]
    fn wire_build_keys_follow_table_order_not_click_order() {
        let table = spellcards_for_class(REIMU);
        // Click order scrambled: table[1] chosen before table[0].
        let chosen = vec![
            table[1].name.to_string(),
            table[0].name.to_string(),
            table[2].name.to_string(),
        ];
        let mut pts = HashMap::new();
        pts.insert(table[0].name.to_string(), 5); // investment follows the CARD
        let build = wire_build(REIMU, 6, &chosen, &pts).expect("valid deck+build");
        // Declared deck normalizes to table order: table[0] is kit index 0,
        // so the 5 points MUST land on key 0 regardless of click order.
        assert_eq!(build.get(&0), Some(&5), "index follows class-table order");
        assert_eq!(build.get(&1), None);
        assert_eq!(build.get(&2), None);
    }

    #[test]
    fn wire_build_rejects_out_of_cap_investments() {
        let table = spellcards_for_class(REIMU);
        let chosen: Vec<String> = table.iter().take(3).map(|c| c.name.to_string()).collect();
        let mut pts = HashMap::new();
        pts.insert(table[0].name.to_string(), 6);
        let err = wire_build(REIMU, 5, &chosen, &pts).unwrap_err();
        assert!(err.contains("capped at 5"), "over-cap draft: {err}");
        pts.insert(table[0].name.to_string(), 5);
        let err = wire_build(REIMU, 5, &chosen, &pts).unwrap_err();
        assert!(err.contains("level 5 has 4"), "too many points: {err}");
    }
}

// ---------- #431: gpui deck declaration screen ----------

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity,
};
use tokio::sync::mpsc;

/// gpui view: declare the duel deck — pick exactly `cap` cards from the
/// class table, then confirm. Confirm sends the validated `DeckChoice`.
pub struct DeckScreen {
    pub class: u32,
    pub level: u32,
    chosen: Vec<String>,
    confirm_tx: mpsc::UnboundedSender<DeckChoice>,
    pub(crate) this: Option<WeakEntity<DeckScreen>>,
}

impl DeckScreen {
    pub fn new(class: u32, level: u32, confirm_tx: mpsc::UnboundedSender<DeckChoice>) -> Self {
        let chosen = default_declaration(class, level);
        Self {
            class,
            level,
            chosen,
            confirm_tx,
            this: None,
        }
    }

    /// Retarget the picker at another class (character select picked one).
    pub fn set_class(&mut self, class: u32, level: u32) {
        self.class = class;
        self.level = level;
        self.chosen = default_declaration(class, level);
    }

    fn toggle(&mut self, name: &str) {
        if let Some(i) = self.chosen.iter().position(|c| c == name) {
            self.chosen.remove(i);
        } else {
            self.chosen.push(name.to_string());
        }
    }
}

impl Render for DeckScreen {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let this = self.this.clone();
        let table = spellcards_for_class(self.class);
        let cap = cap_for_level(self.class, self.level);
        let status = match validate_declaration(self.class, self.level, &self.chosen) {
            Ok(_) => format!("Deck valid — {cap} cards declared"),
            Err(e) => e,
        };
        let cards: Vec<gpui::AnyElement> = table
            .iter()
            .map(|card| {
                let this = this.clone();
                let name = card.name.to_string();
                let chosen = self.chosen.contains(&name);
                let (desc, quote) = spellcard_flavor(&card.name).unwrap_or(("", ""));
                gpui::div()
                    .id(SharedString::from(card.name.to_string()))
                    .m_1()
                    .w(gpui::px(200.0))
                    .p_2()
                    .border_1()
                    .rounded_md()
                    .border_color(if chosen {
                        gpui::rgb(0x66ccff)
                    } else {
                        gpui::rgb(0x666666)
                    })
                    .bg(if chosen {
                        gpui::rgb(0x223044)
                    } else {
                        gpui::rgb(0x1d2026)
                    })
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        gpui::div()
                            .text_sm()
                            .text_color(if chosen {
                                gpui::rgb(0x9fd4ff)
                            } else {
                                gpui::rgb(0xf0f0f0)
                            })
                            .child(format!("{}{}", card.name, if chosen { "  ✓" } else { "" })),
                    )
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .text_xs()
                            .text_color(gpui::rgb(0xffd479))
                            .child(format!("{} AP", card.ap_cost))
                            .child(gpui::div().text_color(gpui::rgb(0xa8c7a8)).child(format!(
                                "range {} · {}",
                                card.range,
                                aoe_label(&card.aoe)
                            ))),
                    )
                    .child(
                        gpui::div()
                            .text_xs()
                            .text_color(gpui::rgb(0xd8d8d8))
                            .child(format!("{}: {}", effect_label(&card.effect), desc)),
                    )
                    .child(
                        gpui::div()
                            .text_xs()
                            .italic()
                            .text_color(gpui::rgb(0x8a8f98))
                            .child(format!("“{quote}”")),
                    )
                    .on_click(move |_, _, cx| {
                        let name = name.clone();
                        if let Some(this) = this.clone() {
                            let _ = this.update(cx, move |view, cx| {
                                view.toggle(&name);
                                cx.notify();
                            });
                        }
                    })
                    .into_any_element()
            })
            .collect();
        let confirm_label = "Confirm deck & enter battle".to_string();
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .bg(gpui::rgb(0x191b1f))
            .text_color(gpui::rgb(0xf0f0f0))
            .child(gpui::div().text_2xl().child(format!(
                "{} — declare your deck ({cap} cards)",
                crate::char_select::character_name(self.class)
            )))
            .child(gpui::div().text_sm().text_color(gpui::rgb(0x8a8f98)).child(
                "Click a card to add or remove it. Each card shows its AP cost, range, and effect.",
            ))
            .child(gpui::div().flex().flex_row().flex_wrap().children(cards))
            .child(gpui::div().text_sm().child(status))
            .child(
                gpui::div()
                    .id("deck-confirm")
                    .mt_2()
                    .px_6()
                    .py_2()
                    .border_1()
                    .border_color(gpui::rgb(0x888888))
                    .cursor_pointer()
                    .child(confirm_label)
                    .on_click(move |_, _, cx| {
                        if let Some(this) = this.clone() {
                            let _ = this.update(cx, move |view, cx| {
                                if let Ok(choice) =
                                    validate_declaration(view.class, view.level, &view.chosen)
                                {
                                    let _ = view.confirm_tx.send(choice);
                                    cx.notify();
                                }
                            });
                        }
                    }),
            )
            .into_any_element()
    }
}
