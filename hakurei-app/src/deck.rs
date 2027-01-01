//! #401 (UI half): deck-declaration logic for the character-select picker.
//!
//! "Spellcard rules": before the duel the player declares their deck —
//! exactly `tier_card_cap` cards from their class table, every card visible,
//! the cap named. Pure functions only (no Bevy) so the rules are unit-tested
//! without a renderer; the server re-validates the wire declaration
//! (`resolve_declared_kit`, landed in PR #402) and answers InvalidArgument
//! naming the full class kit on any mismatch.

use std::collections::HashMap;

use hakurei_content::{Item, RANKED_LEVEL};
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
    /// Points by place in the deck. Empty: whatever the server has saved.
    pub spell_points: HashMap<u32, u32>,
    /// The item to use up for this duel, if any.
    pub item: Option<&'static Item>,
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
        spell_points: HashMap::new(),
        item: None,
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
    fn a_new_deck_is_the_first_cards_of_the_table() {
        let declared = fitted(REIMU, 5, None);
        assert_eq!(declared.len(), 3);
        let table = spellcards_for_class(REIMU);
        assert_eq!(declared[0], table[0].name);
        assert_eq!(declared[1], table[1].name);
        assert_eq!(declared[2], table[2].name);
        // Level 1 player: first card only.
        let l1 = fitted(REIMU, 1, None);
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
        let deck = validate_declaration(REIMU, 6, &chosen).expect("valid deck");
        let build = index_build(&deck, 6, &pts).expect("valid build");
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
        let deck = validate_declaration(REIMU, 5, &chosen).expect("valid deck");
        let err = index_build(&deck, 5, &pts).unwrap_err();
        assert!(err.contains("capped at 5"), "over-cap draft: {err}");
        pts.insert(table[0].name.to_string(), 5);
        let err = index_build(&deck, 5, &pts).unwrap_err();
        assert!(err.contains("level 5 has 4"), "too many points: {err}");
    }
}

// ---------- #431: gpui deck declaration screen ----------

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, div, img, px, rgb, rgba,
};
use hakurei_core::world::character::{ClassId, is_player_faction};
use tokio::sync::mpsc;

use crate::char_select::character_name;
use crate::{art, danmaku, theme};

/// gpui view: the player's deck and spell points. It fills the screen before a
/// duel, and a window while the player walks.
pub struct DeckScreen {
    class: u32,
    level: u32,
    chosen: Vec<String>,
    /// Points by card name, once the server has said what is saved.
    points: Option<HashMap<String, u32>>,
    /// While they are off, cards have none, and the saved ones wait.
    pub points_on: bool,
    /// Whom the player is about to fight. `None` while they only plan.
    opponents: Option<Vec<ClassId>>,
    /// The text about another player, whose deck nobody knows before the duel.
    rival: Option<String>,
    /// Everybody has the same level and no points in this duel.
    ranked: bool,
    /// What the player made, and how many of each.
    helps: Vec<(&'static Item, u32)>,
    /// The item they take along.
    item: Option<&'static Item>,
    /// Decks chosen before, by class.
    decks: HashMap<u32, Vec<String>>,
    confirm_tx: mpsc::UnboundedSender<DeckChoice>,
}

/// The deck chosen before, fitted to the cards the player may hold now.
fn fitted(class: u32, level: u32, before: Option<&Vec<String>>) -> Vec<String> {
    let table = spellcards_for_class(class);
    let mut deck: Vec<String> = Vec::new();
    let all = table.iter().map(|c| c.name.to_string());
    let before = before.into_iter().flatten().cloned();
    for name in before
        .filter(|n| table.iter().any(|c| c.name == n.as_str()))
        .chain(all)
    {
        if deck.len() < cap_for_level(class, level) && !deck.contains(&name) {
            deck.push(name);
        }
    }
    deck
}

/// Put a card in the deck or take it out. A full deck gives up the card that has
/// been in it the longest.
fn toggle(deck: &mut Vec<String>, name: &str, cap: usize) {
    if let Some(i) = deck.iter().position(|c| c == name) {
        deck.remove(i);
        return;
    }
    if deck.len() >= cap {
        deck.remove(0);
    }
    deck.push(name.to_string());
}

impl DeckScreen {
    pub fn new(
        decks: HashMap<u32, Vec<String>>,
        confirm_tx: mpsc::UnboundedSender<DeckChoice>,
    ) -> Self {
        let (class, level) = (hakurei_core::world::REIMU, 1);
        Self {
            class,
            level,
            chosen: fitted(class, level, decks.get(&class)),
            points: None,
            points_on: true,
            opponents: None,
            rival: None,
            ranked: false,
            helps: Vec::new(),
            item: None,
            decks,
            confirm_tx,
        }
    }

    /// Show the deck of this character at this level.
    pub fn set_class(&mut self, class: u32, level: u32) {
        self.class = class;
        self.level = level;
        self.chosen = fitted(class, self.level(), self.decks.get(&class));
    }

    /// The level that counts for the next duel.
    fn level(&self) -> u32 {
        if self.ranked {
            RANKED_LEVEL
        } else {
            self.level
        }
    }

    /// Before a ranked duel, about which `text` says more.
    pub fn set_ranked(&mut self, text: String) {
        self.set_rival(text);
        self.ranked = true;
        self.set_class(self.class, self.level);
    }

    /// The builds the server has saved.
    pub fn set_points(&mut self, points: HashMap<String, u32>) {
        self.points = Some(points);
    }

    /// Before a duel with another player, about which `text` says more.
    pub fn set_rival(&mut self, text: String) {
        self.item = None;
        self.opponents = Some(Vec::new());
        self.rival = Some(text);
    }

    /// Before a duel in this scenario, or with none to look at the cards.
    pub fn set_scenario(&mut self, scenario: Option<&str>) {
        self.item = None;
        self.rival = None;
        if std::mem::take(&mut self.ranked) {
            self.set_class(self.class, self.level);
        }
        self.opponents = scenario.map(|name| {
            let spawns = hakurei_content::find_scenario(name).spawns;
            let foes = spawns.iter().filter(|s| !is_player_faction(s.faction));
            foes.map(|s| s.class).collect()
        });
    }

    pub fn set_helps(&mut self, helps: Vec<(&'static Item, u32)>) {
        self.item = self
            .item
            .filter(|item| helps.iter().any(|(i, _)| i == item));
        self.helps = helps;
    }

    /// The decks chosen so far, by class.
    pub fn decks(&self) -> &HashMap<u32, Vec<String>> {
        &self.decks
    }

    /// The points that count now.
    fn points(&self) -> Option<&HashMap<String, u32>> {
        self.points
            .as_ref()
            .filter(|_| self.points_on && !self.ranked)
    }

    /// Points invested in the cards of the deck.
    fn spent(&self) -> u32 {
        let of = |name| self.points()?.get(name).copied();
        self.chosen.iter().filter_map(of).sum()
    }

    /// The deck with its points, if the rules allow it.
    fn choice(&self) -> Result<DeckChoice, String> {
        let mut deck = validate_declaration(self.class, self.level(), &self.chosen)?;
        if let Some(points) = self.points() {
            let mut build = index_build(&deck, self.level(), points)?;
            // A card without points has to say so, or the server keeps the
            // points saved for it.
            for i in 0..deck.declared_cards.len() as u32 {
                build.entry(i).or_insert(0);
            }
            deck.spell_points = build;
        }
        deck.item = self.item;
        Ok(deck)
    }

    fn confirm(&mut self) {
        if self.opponents.is_none() {
            return;
        }
        if let Ok(choice) = self.choice() {
            let _ = self.confirm_tx.send(choice);
        }
    }

    /// A key the player pressed. Returns whether it meant something here.
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "space" | "enter" if self.opponents.is_some() => self.confirm(),
            _ => {
                let table = spellcards_for_class(self.class);
                let card = key
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| table.get(n.checked_sub(1)?));
                let Some(card) = card else { return false };
                self.toggle(&card.name);
            }
        }
        cx.notify();
        true
    }

    fn toggle(&mut self, name: &str) {
        let cap = cap_for_level(self.class, self.level());
        toggle(&mut self.chosen, name, cap);
        self.decks.insert(self.class, self.chosen.clone());
    }

    /// Points in a card, with buttons to put one in or take one out.
    fn investment(&self, card: &Spellcard, cx: &mut Context<Self>) -> Option<AnyElement> {
        let allowance = spell_point_allowance(self.level());
        let points = self.points()?;
        if allowance == 0 {
            return None;
        }
        if !self.chosen.iter().any(|c| *c == card.name) {
            // Keeps the cards the same height.
            return Some(div().h(px(26.0)).into_any_element());
        }
        if matches!(card.effect, SpellEffect::Freeze) {
            let text = "Spell points do nothing here";
            return Some(
                div()
                    .text_xs()
                    .text_color(rgb(theme::MUTED))
                    .child(text)
                    .into_any_element(),
            );
        }
        let invested = points.get(card.name.as_ref()).copied().unwrap_or(0);
        let button = |sign: &'static str, step: i32, works: bool| {
            let name = card.name.to_string();
            div()
                .id(SharedString::from(format!("{sign}{name}")))
                .size(px(26.0))
                .rounded_sm()
                .border_1()
                .border_color(rgb(theme::LINE))
                .bg(rgb(theme::PANEL))
                .flex()
                .items_center()
                .justify_center()
                .opacity(if works { 1.0 } else { 0.35 })
                .child(theme::title(sign))
                .on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(points) = view.points.as_mut().filter(|_| works) {
                        step_points(points, &name, step);
                        cx.notify();
                    }
                }))
        };
        let less = button("−", -1, invested > 0);
        let more = button("+", 1, invested < POINT_CAP && self.spent() < allowance);
        let pips = (0..POINT_CAP).map(|i| {
            div()
                .size(px(9.0))
                .rounded_full()
                .border_1()
                .border_color(rgb(theme::GOLD))
                .bg(rgba(if i < invested {
                    theme::GOLD << 8 | 0xff
                } else {
                    0
                }))
        });
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(less)
                .child(div().flex().gap_1().children(pips))
                .child(more)
                .into_any_element(),
        )
    }

    /// A card of the character. `card` has its points worked in, `plain` has not.
    fn card(
        &self,
        i: usize,
        plain: &Spellcard,
        card: &Spellcard,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = card.name.to_string();
        let chosen = self.chosen.contains(&name);
        let quote = spellcard_flavor(&card.name).map_or("", |(_, quote)| quote);
        let line = |text: String| div().text_sm().line_height(px(19.0)).child(text);
        let timing = match (card.declared, card.cooldown) {
            (true, n) => format!("Goes off a turn later. Rests {n} turns."),
            (_, 0) => "Any number of times a turn.".into(),
            (_, 1) => "Once per turn.".into(),
            (_, n) => format!("Rests {n} turns after use."),
        };
        let dearer = (card.ap_cost > plain.ap_cost).then(|| {
            let more = card.ap_cost - plain.ap_cost;
            line(format!("Costs {more} AP more with this many points."))
                .text_color(rgb(theme::VERMILION))
        });
        let face = theme::spell_card(
            SharedString::from(name.clone()),
            &name,
            card.ap_cost,
            &card.effect,
            danmaku::style(self.class).color,
            chosen,
        )
        .flex_1()
        .min_h(px(206.0))
        .opacity(if chosen { 1.0 } else { 0.72 })
        .child(line(effect_label(&card.effect)).font_weight(FontWeight::BOLD))
        .child(line(format!(
            "Range {}, {}.",
            card.range,
            aoe_label(&card.aoe)
        )))
        .child(line(timing))
        .children(dearer)
        .child(
            div()
                .text_xs()
                .line_height(px(17.0))
                .text_color(rgb(theme::SUMI_SOFT))
                .child(format!("“{quote}”")),
        )
        .child(
            div()
                .mt_auto()
                .text_sm()
                .text_color(rgb(if chosen {
                    theme::VERMILION
                } else {
                    theme::SUMI_SOFT
                }))
                .font_weight(FontWeight::BOLD)
                .child(if chosen {
                    "✓ In your deck"
                } else {
                    "Add to deck"
                }),
        )
        .on_click(cx.listener(move |view, _, _, cx| {
            view.toggle(&name);
            cx.notify();
        }));
        div()
            .relative()
            .w(px(204.0))
            .flex()
            .flex_col()
            .gap_2()
            .child(face)
            // Beside the card and not in it, or the card's border crosses it.
            .child(
                div()
                    .absolute()
                    .top(px(-8.0))
                    .right(px(-4.0))
                    .child(theme::keycap((i + 1).to_string())),
            )
            .children(self.investment(card, cx))
    }

    /// Every card of the character, and what the player may still choose.
    fn table(&self, cx: &mut Context<Self>) -> AnyElement {
        let table = spellcards_for_class(self.class);
        let cap = cap_for_level(self.class, self.level());
        let none = HashMap::new();
        let points = self.points().unwrap_or(&none);
        let effective = effective_kit(self.class, self.level(), &self.chosen, points);
        let effective = effective.unwrap_or_default();
        let cards: Vec<_> = table
            .iter()
            .enumerate()
            .map(|(i, plain)| {
                let card = effective.iter().find(|c| c.name == plain.name);
                self.card(i, plain, card.unwrap_or(plain), cx)
            })
            .collect();
        let allowance = spell_point_allowance(self.level());
        let left = allowance.saturating_sub(self.spent());
        let muted = |text: String| div().text_sm().text_color(rgb(theme::MUTED)).child(text);
        let next = match self.level() {
            0..=2 => Some("A second card at level 3."),
            3..=4 => Some("A third card at level 5."),
            _ => None,
        };
        let points = match (allowance, &self.points) {
            _ if self.ranked => {
                format!("Everybody has level {RANKED_LEVEL} here, and no spell points.")
            }
            _ if !self.points_on => "Spell points are switched off for now.".to_string(),
            (0, _) => "Spell points start at level 2.".to_string(),
            (_, None) => "Asking the shrine for your spell points…".to_string(),
            _ => format!("{left} of {allowance} spell points left."),
        };
        let problem = self.choice().err().map(|_| {
            let text = if self.chosen.len() < cap {
                format!("Choose {} more.", cap - self.chosen.len())
            } else {
                "More points are spent than you have. Take some back.".into()
            };
            div().text_sm().text_color(rgb(theme::GOLD)).child(text)
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(muted(format!(
                        "{} of {cap} chosen for {}.",
                        self.chosen.len(),
                        character_name(self.class),
                    )))
                    .children(next.map(|text| muted(text.into())))
                    .child(muted(points))
                    .children(problem),
            )
            .child(div().flex().gap_3().children(cards))
            .into_any_element()
    }

    /// What the player can take along, if they have made anything.
    fn helps(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.helps.is_empty() || self.rival.is_some() {
            return None;
        }
        let nothing = std::iter::once((None, "Nothing".to_string()));
        let items = self.helps.iter();
        let items = items.map(|(item, n)| (Some(*item), format!("{} ({n})", item.name)));
        let choices = nothing.chain(items).enumerate().map(|(i, (item, label))| {
            let chosen = self.item == item;
            let edge = if chosen { theme::GOLD } else { theme::LINE };
            div()
                .id(("help", i))
                .px_3()
                .py_1()
                .rounded_sm()
                .border_1()
                .border_color(rgb(edge))
                .text_sm()
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(theme::GOLD)))
                .child(label)
                .on_click(cx.listener(move |deck, _, _, cx| {
                    deck.item = item;
                    cx.notify();
                }))
        });
        let choices: Vec<_> = choices.collect();
        let about = self.item.map_or("", |item| item.about);
        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(theme::title("Bring one item"))
            .children(choices)
            .child(div().text_sm().text_color(rgb(theme::MUTED)).child(about));
        Some(row.into_any_element())
    }

    /// Whom the player will fight, with the names of their cards: the rule of a
    /// duel is that both sides know them.
    fn foes(&self, foes: &[ClassId]) -> impl IntoElement + use<> {
        let mut kinds: Vec<(ClassId, usize)> = Vec::new();
        for class in foes {
            match kinds.iter_mut().find(|(c, _)| c == class) {
                Some((_, n)) => *n += 1,
                None => kinds.push((*class, 1)),
            }
        }
        let foes = kinds.into_iter().map(|(class, n)| {
            let cards = hakurei_content::kit_for_class(class).spellcards;
            let cards: Vec<_> = cards.iter().map(|c| c.name.to_string()).collect();
            let name = match n {
                1 => character_name(class).to_string(),
                n => format!("{} ×{n}", character_name(class)),
            };
            div()
                .flex()
                .items_center()
                .gap_3()
                .max_w(px(420.0))
                .children(
                    art::class_figure(class, 96.0)
                        .map(|f| img(f).flex_none().w(px(60.0)).h(px(80.0))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(theme::title(name).text_lg())
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(theme::MUTED))
                                .child(cards.join(", ")),
                        ),
                )
        });
        theme::night()
            .border_color(rgb(theme::FOE))
            .p_3()
            .flex()
            .gap_6()
            .children(foes)
            .children(self.rival.clone())
    }
}

impl Render for DeckScreen {
    fn render(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let table = self.table(cx);
        let Some(foes) = &self.opponents else {
            return table;
        };
        let helps = self.helps(cx);
        let label = match self.ranked {
            true => "Find an opponent",
            false => "Enter battle",
        };
        let confirm = match self.choice() {
            Ok(_) => theme::primary("deck-confirm", label)
                .on_click(cx.listener(|view, _, _, _| view.confirm())),
            Err(_) => theme::primary_disabled("deck-confirm", label),
        };
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(theme::NIGHT))
            .text_color(rgb(theme::TEXT))
            .children(art::backdrop_layer("hakurei_shrine"))
            .child(theme::shade(0.0, 0xd8, 0xa0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(theme::title("Declare your spell cards").text_3xl())
                    .child(self.foes(foes))
                    .child(table)
                    .children(helps)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(confirm)
                            .child(theme::keycap("Enter")),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use hakurei_core::world::REIMU;

    fn names(cards: &[&str]) -> Vec<String> {
        cards.iter().map(|c| c.to_string()).collect()
    }

    fn screen(level: u32) -> DeckScreen {
        let mut screen = DeckScreen::new(HashMap::new(), mpsc::unbounded_channel().0);
        screen.set_class(REIMU, level);
        screen
    }

    #[test]
    fn a_full_deck_swaps_its_oldest_card() {
        let mut deck = names(&["a", "b"]);
        toggle(&mut deck, "c", 2);
        assert_eq!(deck, names(&["b", "c"]));
        toggle(&mut deck, "b", 2);
        assert_eq!(deck, names(&["c"]));
    }

    #[test]
    fn a_deck_is_remembered_and_grows_with_the_level() {
        let mut deck = screen(1);
        deck.toggle("Evil-Expelling");
        deck.set_class(hakurei_core::world::MARISA, 1);
        deck.set_class(REIMU, 1);
        assert_eq!(deck.chosen, names(&["Evil-Expelling"]));
        deck.set_class(REIMU, 3);
        assert_eq!(deck.chosen, names(&["Evil-Expelling", "Dream Seal"]));
    }

    #[test]
    fn points_taken_back_are_sent_as_zero() {
        let mut deck = screen(3);
        assert!(
            deck.choice().unwrap().spell_points.is_empty(),
            "not known yet"
        );
        deck.set_points(HashMap::from([("Dream Seal".to_string(), 2)]));
        let sent = deck.choice().unwrap().spell_points;
        assert_eq!(sent, HashMap::from([(0, 2), (1, 0)]));
        deck.set_points(HashMap::from([("Dream Seal".to_string(), 3)]));
        assert!(deck.choice().is_err(), "level 3 has two points");
        deck.points_on = false;
        assert!(deck.choice().unwrap().spell_points.is_empty());
    }
}
