//! Account-level progression (#79): XP, levels, and unlock slots per class.
//!
//! Pure data + deterministic rules — no actor, transport, or storage
//! coupling. The server owns a `ProgressionStore`; the sim never sees sheets
//! (progression is pre-battle configuration, ADR-001 invariant).
//!
//! Grant rules (slice 1 + #230): win 100 / loss 60, with a -25% diminishing
//! factor per repeat of the same scenario (anti-farm guard; losses exempt the
//! first repeat and floor at half base so beginners keep earning). Level
//! thresholds are cumulative: level N requires
//! `100 * N * (N + 1) / 2` total XP (arithmetic series — smooth early curve).

use std::collections::HashMap;

/// #184 slice 1: THE single source of truth for the level curve — cumulative
/// XP required to attain `level` from the L1 baseline (L2@100, L3@300,
/// L4@600). Every consumer — the live progression store, the durable sheet,
/// HUD unlock callouts, future prestige/milestone systems — must derive from
/// this function. Duplicate curve definitions are what let the live store
/// level at half the HUD's advertised pace (#292 root cause).
pub fn xp_to_reach(level: u32) -> u64 {
    let n = u64::from(level.saturating_sub(1));
    100 * n * (n + 1) / 2
}

/// #184 slice 2: milestone budget bonuses — vertical depth beyond kit width.
/// A player at L7+ spawns with +1 AP, at L9+ with +2 AP and +1 MP on top of
/// `kit_for_tier`'s tier budget. Milestones give the post-L3 grind (grant
/// tail 16-31 XP vs 600/1000/1500 thresholds) concrete payoffs instead of
/// number-less level ups. Single source of truth, same rule as the curve.
pub fn milestone_budget_bonus(level: u32) -> (u32, u32) {
    match level {
        0..=6 => (0, 0),
        7..=8 => (1, 0),
        _ => (2, 1),
    }
}

/// #184 slice 2: the named milestone reached at `level`, if any — for HUD
/// unlock callouts ("L7: +1 AP milestone").
pub fn milestone_label(level: u32) -> Option<&'static str> {
    match level {
        7 => Some("+1 AP milestone"),
        9 => Some("+2 AP · +1 MP milestone"),
        _ => None,
    }
}

/// #316/#317: per-point value shared by Damage/Drain/Glyph (single rate — no
/// card type is a strictly dominant investment). Each point is worth at
/// least +1 flat so integer truncation never zeroes out a small base's
/// first point. it33 panel (+7%/pt, was +20%): one maxed signature card
/// (+100% at the old cap) swept every tier to 100% — 48/48 gate rows
/// changed, sig curve flat 100/100/100. NOTE: for bases <= 14 the min
/// +1/pt flat dominates the rate at high point counts (max(..., pts)
/// floors the cap bonus at +5), so the exact rate only moves large-base
/// cards; the it33 probes confirmed +4%/pt and +7%/pt produce
/// byte-identical gates for that reason.
fn point_bonus(base: u32, pts: u32) -> u32 {
    (base * 7 * pts / 100).max(pts)
}

/// #183 slice 1: spell-point build overlay. `points` maps a kit card index
/// to invested points (cap 5). Effects (#316-normalized):
/// - Damage/Drain/Glyph: +7% per point (it33 panel rate cut; was +20%),
///   linear on the base value — ONE shared rate, so Glyph is no longer the
///   strictly dominant max-out and single-hit cards are no longer the
///   weakest investment.
/// - Each invested point is worth at least +1 flat: integer truncation
///   never eats a small base's first point (base-3 nuke, base-3 glyph).
/// - Push/Pull: +1 cell per 2 points, rounded UP — a base-1 shove gains
///   from the first point too.
/// - Freeze: NOT scalable — its 1-turn lock + thaw immunity is pinned by
///   the #63 chain-lock invariant, so points cannot change it. Freeze is
///   therefore TAX-EXEMPT: investing in it never trips the AP tax (a
///   taxed no-op is a pure trap — #316).
/// - AP cost: progressive investment tax — +1 AP at 4 points, +2 AP at
///   the 5-point cap (it33 panel decision, 3 critics 2-1 over a rate cut:
///   a maxed card at +100% damage is bought with real tempo, the genre's
///   true currency; a flat +1 tax priced <20% of any tier's turn budget
///   and a single maxed signature card swept the whole ladder to 100/100/100).
/// Deterministic and pure: same kit + same build == same effective kit.
pub fn apply_spell_points(
    kit: crate::world::types::KitSpec,
    points: &HashMap<u32, u32>,
) -> crate::world::types::KitSpec {
    let mut cards = kit.spellcards;
    for (idx, pts) in points {
        let pts = (*pts).min(5);
        let Some(card) = cards.get_mut(*idx as usize) else {
            continue;
        };
        match card.effect {
            crate::world::character::SpellEffect::Damage(d) => {
                card.effect = crate::world::character::SpellEffect::Damage(d + point_bonus(d, pts));
            }
            crate::world::character::SpellEffect::Drain(d) => {
                card.effect = crate::world::character::SpellEffect::Drain(d + point_bonus(d, pts));
            }
            crate::world::character::SpellEffect::Push(c) => {
                card.effect = crate::world::character::SpellEffect::Push(c + (pts + 1) / 2);
            }
            crate::world::character::SpellEffect::Pull(c) => {
                card.effect = crate::world::character::SpellEffect::Pull(c + (pts + 1) / 2);
            }
            crate::world::character::SpellEffect::Glyph { damage, duration } => {
                card.effect = crate::world::character::SpellEffect::Glyph {
                    damage: damage + point_bonus(damage, pts),
                    duration,
                };
            }
            crate::world::character::SpellEffect::Freeze => {}
        }
        if pts >= 4 && !matches!(card.effect, crate::world::character::SpellEffect::Freeze) {
            // it33 panel (2-1): progressive tax — the 5-point cap costs +2 AP
            // total; 4 points still costs +1. Freeze stays exempt (#316).
            card.ap_cost += if pts >= 5 { 2 } else { 1 };
        }
    }
    crate::world::types::KitSpec {
        spellcards: cards,
        budgets: kit.budgets,
    }
}

/// One subject's persistent sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSheet {
    pub subject: String,
    pub xp: u64,
    pub level: u32,
    /// Repeat counter per scenario for the diminishing grant (session-scope).
    pub scenario_plays: HashMap<String, u32>,
}

impl CharacterSheet {
    pub fn new(subject: impl Into<String>) -> Self {
        Self {
            subject: subject.into(),
            xp: 0,
            level: 1,
            scenario_plays: HashMap::new(),
        }
    }

    /// Cumulative XP required to attain `level` from the L1 baseline.
    /// #292: unified with `hakurei_server::sheet::xp_for_level` — one curve,
    /// one truth. L2 at 100, L3 at 300, L4 at 600 (the "L3 = 300" contract
    /// the HUD unlock callouts and kit-tier gates assume). The old formula
    /// (`100 * n * (n+1) / 2`) needed 300 XP for L2 and 600 for L3, so the
    /// live store leveled players at HALF the pace every other surface
    /// (HUD bar, unlock callouts, kit tiers, design docs) promised.
    fn threshold(level: u32) -> u64 {
        crate::progression::xp_to_reach(level)
    }

    /// Apply an XP grant, advancing the level while thresholds hold.
    /// Returns the number of levels gained.
    fn apply_xp(&mut self, amount: u64) -> u32 {
        self.xp += amount;
        let before = self.level;
        while Self::threshold(self.level + 1) <= self.xp {
            self.level += 1;
        }
        self.level - before
    }
}

/// #401: the card cap a mastery tier allows — `kit_for_tier`'s width rule
/// (`min(table_len, tier)`) exposed so the join handshake can validate a
/// declared deck against the same number the gate models.
pub fn tier_card_cap(class: crate::world::character::ClassId, tier: usize) -> usize {
    crate::world::character::spellcards_for_class(class)
        .len()
        .min(tier.max(1))
}

/// #401 (UI half): the mastery tier a level gates — one truth shared by the
/// server's sheet (`kit_tier`) and the desktop client's deck picker, so both
/// sides always agree on how many cards a declaration must name.
/// L1-2: first card only, L3-4: first two, L5+: the full table (width-capped).
pub fn kit_tier_for_level(level: u32) -> usize {
    match level {
        0..=2 => 1,
        3..=4 => 2,
        _ => 3,
    }
}

/// #364: the enemy-side difficulty rung a player level meets — the gate's
/// L1/L3/L7 rungs. Lives beside `kit_tier_for_level` so the server spawn
/// path and the leveled_balance gate always agree on which rung a level
/// maps to: levels 1-2 fight the authored intro field, 3-6 the mid ladder,
/// 7+ the endgame field (enemy bulk/boss factor/ambush tables in
/// `hakurei_content::tier_scaling`).
pub fn enemy_tier_for_level(level: u32) -> u32 {
    match level {
        0..=2 => 1,
        3..=6 => 3,
        _ => 7,
    }
}

/// Why a declared deck (#401) was rejected. Rendered into the join
/// handshake's `InvalidArgument` detail alongside the class's full kit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredKitError {
    UnknownCard { name: String },
    Duplicate { name: String },
    TooMany { got: usize, cap: usize },
    TooFew { got: usize, cap: usize },
}

impl std::fmt::Display for DeclaredKitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownCard { name } => {
                write!(f, "unknown card {name:?} for this class")
            }
            Self::Duplicate { name } => write!(f, "card {name:?} declared twice"),
            Self::TooMany { got, cap } => {
                write!(f, "declared {got} cards, mastery cap is {cap}")
            }
            Self::TooFew { got, cap } => {
                write!(f, "declared {got} cards, mastery cap requires {cap}")
            }
        }
    }
}

/// #401: resolve a player-declared deck into the kit that spawns.
///
/// The mastery cap ("spellcard rules": declare your deck before the duel) is
/// a VISIBLE choice — the player names exactly `tier_card_cap` cards from
/// their class table; nothing is silently dropped. An EMPTY declaration
/// falls back to the legacy table-order fill (`kit_for_tier`), so existing
/// clients and the A2A agent keep joining unchanged.
///
/// Table-order invariant: `apply_spell_points` keys builds by kit card
/// INDEX, so a declared subset must occupy the same slots the full table
/// would — declaration order never re-maps a saved build.
pub fn resolve_declared_kit(
    class: crate::world::character::ClassId,
    tier: usize,
    declared: &[String],
) -> Result<crate::world::types::KitSpec, DeclaredKitError> {
    if declared.is_empty() {
        return Ok(crate::world::sim::kit_for_tier(class, tier));
    }
    let table = crate::world::character::spellcards_for_class(class);
    let cap = tier_card_cap(class, tier);
    if declared.len() > cap {
        return Err(DeclaredKitError::TooMany {
            got: declared.len(),
            cap,
        });
    }
    let mut seen: Vec<&str> = Vec::with_capacity(declared.len());
    for name in declared {
        if !table.iter().any(|c| c.name == name.as_str()) {
            return Err(DeclaredKitError::UnknownCard { name: name.clone() });
        }
        if seen.contains(&name.as_str()) {
            return Err(DeclaredKitError::Duplicate { name: name.clone() });
        }
        seen.push(name.as_str());
    }
    if declared.len() < cap {
        return Err(DeclaredKitError::TooFew {
            got: declared.len(),
            cap,
        });
    }
    // Budgets stay `kit_for_tier`'s rule — declaration changes WHICH cards,
    // never the tier's AP/MP envelope.
    let budgets = crate::world::sim::kit_for_tier(class, tier).budgets;
    Ok(crate::world::types::KitSpec {
        spellcards: table
            .into_iter()
            .filter(|c| seen.contains(&c.name))
            .collect(),
        budgets,
    })
}

/// How one resolved battle ended for one subject (#268).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Win,
    Loss,
    /// #262 terminal draw (mutual elimination): both sides died to the
    /// sudden-death escalation chip. #268 policy: a draw pays half a loss
    /// so turtling to escalation is strictly worse than losing.
    Draw,
}

/// XP for a resolved battle.
/// `repeat` = how many times this subject already played this scenario
/// (0 = first time).
///
/// #230: losses are learning reps, not farm. The loss base is raised to 60
/// (60% of a win), the FIRST repeat is exempt from decay, and the loss grant
/// never falls below half base — three straight losses at one scenario pay
/// 165 XP >= 1.5x a single win. Wins keep the strict anti-farm geometric
/// decay (100, 75, 56...) unchanged.
///
/// #268: a draw pays `loss / 2` floored at 30 and clamped to at most
/// `loss - 1`, so forcing a draw by turtling to escalation can never
/// out-pay an honest loss at any repeat index.
pub fn grant_for(outcome: Outcome, repeat: u32) -> u64 {
    match outcome {
        Outcome::Win => {
            let base: u64 = 100;
            let repeats = repeat.min(6);
            base * 3u64.pow(repeats) / 4u64.pow(repeats)
        }
        Outcome::Loss => {
            let base: u64 = 60;
            if repeat <= 1 {
                return base; // first two plays at full loss value (learning reps)
            }
            let repeats = (repeat - 1).min(6);
            let decayed = base * 3u64.pow(repeats) / 4u64.pow(repeats);
            let floored = decayed.max(base / 2); // losing never approaches zero
            // Anti-inversion (Cycle-6 panel): a loss must never out-pay a win at
            // the same repeat index — the 30 floor would exceed the capped win
            // tail (23 at repeat 5), making losing the optimal farm route.
            floored.min(grant_for(Outcome::Win, repeat).saturating_sub(1))
        }
        Outcome::Draw => {
            // #268: a draw pays `loss / 2`, clamped to at most `loss - 1`, so
            // forcing a draw by turtling to escalation can never out-pay an
            // honest loss at any repeat index.
            // #289: the flat 30 floor made repeats 2-4 near-ties (draw paid
            // 67-97% of a loss — a 3 XP gap at r3-r4). The floor now applies
            // ONLY to repeats 0-1 (learning reps); deeper repeats pay the
            // true half-loss so forcing mutual elimination decays alongside
            // every other route.
            let loss = grant_for(Outcome::Loss, repeat);
            let half = loss / 2;
            if repeat <= 1 {
                half.max(30).min(loss.saturating_sub(1))
            } else {
                half.min(loss.saturating_sub(1))
            }
        }
    }
}

/// Outcome of a resolved battle for one subject.
pub struct BattleOutcome {
    pub outcome: Outcome,
    pub scenario: String,
}

/// Record a resolved battle into the sheet; returns (xp granted, levels gained).
pub fn record_battle(sheet: &mut CharacterSheet, outcome: &BattleOutcome) -> (u64, u32) {
    let plays = sheet
        .scenario_plays
        .entry(outcome.scenario.clone())
        .or_insert(0);
    let grant = grant_for(outcome.outcome, *plays);
    *plays += 1;
    let levels = sheet.apply_xp(grant);
    (grant, levels)
}

/// In-memory progression store keyed by subject. The Postgres-backed store
/// wraps this same map with load/save through the checkpoint pool.
#[derive(Default)]
pub struct ProgressionStore {
    sheets: HashMap<String, CharacterSheet>,
}

impl ProgressionStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, subject: &str) -> Option<&CharacterSheet> {
        self.sheets.get(subject)
    }

    pub fn get_or_create(&mut self, subject: &str) -> &mut CharacterSheet {
        self.sheets
            .entry(subject.to_string())
            .or_insert_with(|| CharacterSheet::new(subject))
    }

    /// Record a resolved battle for `subject`; returns (xp, levels gained).
    pub fn record(&mut self, subject: &str, outcome: &BattleOutcome) -> (u64, u32) {
        let sheet = self.get_or_create(subject);
        record_battle(sheet, outcome)
    }

    /// #216: rehydrate from durable storage at boot. Takes an iterator of
    /// (subject, sheet snapshot) and seeds the live store so XP, level, and
    /// per-scenario play counters survive a restart. Existing live sheets
    /// win (rehydration runs before any battle activity, so this is just a
    /// bulk insert with overwrite semantics).
    pub fn rehydrate<I, S>(&mut self, sheets: I)
    where
        I: IntoIterator<Item = (S, u64, u32, HashMap<String, u32>)>,
        S: Into<String>,
    {
        for (subject, xp, level, plays) in sheets {
            let subject = subject.into();
            self.sheets.insert(
                subject.clone(),
                CharacterSheet {
                    subject,
                    xp,
                    level,
                    scenario_plays: plays,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_win_grants_full_xp_and_first_level() {
        let mut s = CharacterSheet::new("p");
        // #292: level 2 threshold is 100 (one curve everywhere); a single
        // 100-grant crosses exactly into it.
        let (xp, levels) = record_battle(
            &mut s,
            &BattleOutcome {
                outcome: Outcome::Win,
                scenario: "skirmish".into(),
            },
        );
        assert_eq!(xp, 100);
        assert_eq!(levels, 1, "100 XP crosses the unified L2 threshold");
        assert_eq!(s.level, 2);
    }

    #[test]
    fn wins_accumulate_to_level_up() {
        let mut s = CharacterSheet::new("p");
        let o = BattleOutcome {
            outcome: Outcome::Win,
            scenario: "skirmish".into(),
        };
        // Diminishing: 100, 75, 56... cumulative crosses the L3 bar (300)
        // at ~5 wins under the unified curve (#292).
        let mut total = 0;
        for _ in 0..10 {
            let (g, _) = record_battle(&mut s, &o);
            total += g;
        }
        assert!(s.level > 1, "ten wins must level up (total {total})");
    }

    #[test]
    fn diminishing_repeat_grant_shrinks() {
        assert!(grant_for(Outcome::Win, 0) > grant_for(Outcome::Win, 1));
        assert!(grant_for(Outcome::Win, 1) > grant_for(Outcome::Win, 2));
        assert_eq!(grant_for(Outcome::Loss, 0), 60);
    }

    /// #230 acceptance: three consecutive losses at one scenario yield at
    /// least 1.5x a single win's XP (learning reps stay valuable).
    #[test]
    fn three_losses_beat_one_point_five_wins() {
        let three_losses =
            grant_for(Outcome::Loss, 0) + grant_for(Outcome::Loss, 1) + grant_for(Outcome::Loss, 2);
        let win = grant_for(Outcome::Win, 0);
        assert!(
            three_losses * 2 >= win * 3,
            "3 losses ({three_losses}) must be >= 1.5x a win ({win})"
        );
    }

    /// #230 acceptance: anti-farm preserved — repeated WINS still decay.
    #[test]
    fn win_farming_still_decays() {
        let first = grant_for(Outcome::Win, 0);
        let fifth = grant_for(Outcome::Win, 4);
        assert!(
            fifth < first,
            "win repeat 5 ({fifth}) must decay below first ({first})"
        );
    }

    /// #230: the loss grant floors at half base while that stays under the
    /// win tail; the anti-inversion clamp caps it below the win grant at
    /// deep repeats instead (a loss never out-pays a win at the same index).
    /// #252: enforce a MINIMUM margin too — the tail premium is +1 XP at
    /// indices 5-7, fragile against any future multiplier/rounding change.
    /// The floor is 1 today (the current curve's honest tail); a conscious
    /// constant, bumpable when the curve is deliberately retuned.
    #[test]
    fn deep_loss_repeat_never_outpays_win() {
        const MIN_WIN_PREMIUM: u64 = 1;
        for repeat in 0..40 {
            let loss = grant_for(Outcome::Loss, repeat);
            let win = grant_for(Outcome::Win, repeat);
            assert!(
                win - loss >= MIN_WIN_PREMIUM,
                "repeat {repeat}: win premium ({}) below floor {MIN_WIN_PREMIUM} (win {win}, loss {loss})",
                win - loss
            );
        }
        // The floor binds once decay reaches it (repeat 4: decayed 30) and the
        // clamp dominates afterwards (repeat 5+: capped just under the win tail).
        assert_eq!(
            grant_for(Outcome::Loss, 4),
            30,
            "floor applies once decay reaches it"
        );
        assert_eq!(
            grant_for(Outcome::Loss, 5),
            22,
            "clamped to win tail 23 minus 1"
        );
        assert_eq!(
            grant_for(Outcome::Loss, 50),
            16,
            "deep loss follows the capped win tail"
        );
    }

    /// #184 slice 2: milestone bonuses are monotone and gated at L7/L9.
    #[test]
    fn milestone_budgets_gate_at_l7_and_l9() {
        assert_eq!(milestone_budget_bonus(1), (0, 0));
        assert_eq!(milestone_budget_bonus(6), (0, 0));
        assert_eq!(milestone_budget_bonus(7), (1, 0));
        assert_eq!(milestone_budget_bonus(8), (1, 0));
        assert_eq!(milestone_budget_bonus(9), (2, 1));
        assert_eq!(milestone_label(7), Some("+1 AP milestone"));
        assert_eq!(milestone_label(9), Some("+2 AP · +1 MP milestone"));
        assert_eq!(milestone_label(6), None);
    }

    #[test]
    fn store_records_per_subject() {
        let mut store = ProgressionStore::new();
        let o = BattleOutcome {
            outcome: Outcome::Win,
            scenario: "sdm".into(),
        };
        let (a, _) = store.record("x", &o);
        let (b, _) = store.record("y", &o);
        assert_eq!(a, b, "fresh subjects get identical grants");
        let (c, _) = store.record("x", &o);
        assert!(c < a, "repeat grant diminishes for x only");
    }

    /// #216: rehydration restores XP, level, and play counters so a restart
    /// cannot reset diminishing grants (anti-farm state must persist).
    #[test]
    fn rehydrate_restores_plays_and_xp() {
        let mut store = ProgressionStore::new();
        store.rehydrate([(
            "reborn-player",
            450u64,
            3u32,
            [("skirmish".to_string(), 4u32)].into_iter().collect(),
        )]);

        // The sheet is visible and carries the restored state.
        let sheet = store.get("reborn-player").expect("rehydrated");
        assert_eq!(sheet.xp, 450);
        assert_eq!(sheet.level, 3);
        assert_eq!(sheet.scenario_plays["skirmish"], 4);

        // Anti-farm decay continues from the restored counter, NOT from zero:
        // win grants for a 4-times-played scenario are the decayed tail.
        let (xp, _) = store.record(
            "reborn-player",
            &BattleOutcome {
                outcome: Outcome::Win,
                scenario: "skirmish".into(),
            },
        );
        assert_eq!(
            xp,
            grant_for(Outcome::Win, 4),
            "restart must NOT reset the repeat counter (anti-farm decay continues)"
        );
    }

    /// #216: rehydrating the same subject twice is a no-op (boot runs once,
    /// but the bulk insert must not corrupt live state if it ever reruns).
    #[test]
    fn rehydrate_is_idempotent_per_subject() {
        let mut store = ProgressionStore::new();
        let rows = [(
            "p",
            200u64,
            2u32,
            [("sdm".to_string(), 1u32)].into_iter().collect(),
        )];
        store.rehydrate(rows.iter().cloned());
        store.rehydrate(rows);
        let sheet = store.get("p").expect("present");
        assert_eq!(sheet.xp, 200);
        assert_eq!(sheet.scenario_plays["sdm"], 1);
    }

    /// #268 acceptance: the draw economy makes turtling-to-escalation
    /// strictly worse than losing, at every repeat index. The draw floor is
    /// 30 wherever the clamp permits it (loss >= 31); deeper, where the loss
    /// grant itself decays under 31, the anti-inversion clamp wins and the
    /// draw tracks just below the loss (a draw must NEVER out-pay a loss).
    #[test]
    fn draw_strictly_worse_than_loss_at_every_repeat() {
        for repeat in 0..40 {
            let loss = grant_for(Outcome::Loss, repeat);
            let draw = grant_for(Outcome::Draw, repeat);
            assert!(
                draw < loss,
                "repeat {repeat}: draw ({draw}) must be strictly below loss ({loss})"
            );
            if repeat <= 1 {
                assert_eq!(draw, 30, "repeat {repeat}: draw floor 30 (learning reps)");
            } else {
                assert_eq!(
                    draw,
                    loss / 2,
                    "repeat {repeat}: deep draw pays true half-loss (#289)"
                );
            }
            // A draw also never out-pays a win at the same index (transitively
            // implied by draw < loss < win, but asserted for direct evidence).
            let win = grant_for(Outcome::Win, repeat);
            assert!(
                draw < win,
                "repeat {repeat}: draw ({draw}) below win ({win})"
            );
        }
    }

    /// #268: first-time draw pays exactly half a first-time loss (30 of 60).
    #[test]
    fn first_draw_pays_half_of_first_loss() {
        assert_eq!(grant_for(Outcome::Draw, 0), 30);
        assert_eq!(grant_for(Outcome::Loss, 0), 60);
    }

    /// #289: at repeats 2-4 the flat 30 floor made forced draws near-ties
    /// with losses (67-97% of a loss). The floor now applies only to
    /// repeats 0-1; deeper draws pay true half-loss so the draw/loss gap
    /// stays meaningful where most learning reps happen.
    #[test]
    fn deep_repeat_draws_no_longer_near_tie_losses() {
        assert_eq!(grant_for(Outcome::Draw, 2), 22, "r2: half of loss 45");
        assert_eq!(grant_for(Outcome::Draw, 3), 16, "r3: half of loss 33");
        assert_eq!(grant_for(Outcome::Draw, 4), 15, "r4: half of loss 30");
        for repeat in 2..12 {
            let loss = grant_for(Outcome::Loss, repeat);
            let draw = grant_for(Outcome::Draw, repeat);
            assert!(
                loss - draw >= 8,
                "repeat {repeat}: draw ({draw}) must trail loss ({loss}) by a meaningful margin"
            );
        }
    }
}

#[cfg(test)]
mod build_tests {
    use super::*;
    use crate::world::character::{REIMU, spellcards_for_class};
    use crate::world::types::KitSpec;

    /// #183 slice 1 acceptance: two same-class characters with different
    /// builds resolve to DIFFERENT effective kits.
    #[test]
    fn builds_differentiate_same_class() {
        let base = KitSpec {
            spellcards: spellcards_for_class(REIMU),
            budgets: (7, 5),
        };
        let mut damage_build = std::collections::HashMap::new();
        damage_build.insert(0u32, 5u32); // max the nuke
        let mut control_build = std::collections::HashMap::new();
        control_build.insert(2u32, 2u32); // light investment in card 2

        let k_base = apply_spell_points(base.clone(), &Default::default());
        let k_dmg = apply_spell_points(base.clone(), &damage_build);
        let k_ctl = apply_spell_points(base.clone(), &control_build);

        // Damage build: card 0 hits harder and costs more (4+ point tax).
        let (b0, d0, c0) = (
            &base.spellcards[0],
            &k_dmg.spellcards[0],
            &k_ctl.spellcards[0],
        );
        assert_ne!(b0, d0, "investment changes the card");
        assert_eq!(b0, c0, "uninvested index is untouched by another build");
        if let crate::world::character::SpellEffect::Damage(bd) = b0.effect {
            if let crate::world::character::SpellEffect::Damage(dd) = d0.effect {
                assert_eq!(
                    dd,
                    bd + ((bd * 7 * 5) / 100).max(5),
                    "5 points = max(+35%, +5 flat) (it33 rate cut; min +1/pt floors small bases)"
                );
            } else {
                panic!("effect kind changed");
            }
        }
        assert_eq!(
            d0.ap_cost,
            b0.ap_cost + 2,
            "5 points (cap) pays the progressive tax: +2 AP total (it33 panel)"
        );

        // All three effective kits are distinct objects of comparison.
        assert_ne!(k_dmg, k_base);
        assert_ne!(k_ctl, k_base);
        assert_ne!(k_dmg, k_ctl);

        // Points beyond the cap clamp (7 invested behaves like 5).
        let mut over = std::collections::HashMap::new();
        over.insert(0u32, 9u32);
        assert_eq!(apply_spell_points(base.clone(), &over), k_dmg, "cap at 5");
    }

    /// #316 acceptance 1: Freeze investment must not be a NEGATIVE trap.
    /// Freeze cannot scale (#63 chain-lock pins the 1-turn lock), so it is
    /// tax-exempt: 5 points leave Perfect Freeze byte-identical, AP cost
    /// included.
    #[test]
    fn freeze_investment_is_tax_exempt() {
        use crate::world::character::{CIRNO, spellcards_for_class};
        let base = KitSpec {
            spellcards: spellcards_for_class(CIRNO),
            budgets: (9, 7),
        };
        let mut build = std::collections::HashMap::new();
        build.insert(0u32, 5u32); // Perfect Freeze is card 0
        let built = apply_spell_points(base.clone(), &build);
        assert_eq!(
            built.spellcards[0], base.spellcards[0],
            "freeze card is unscaled and untaxed (#316)"
        );
    }

    /// #316 acceptance 3: integer truncation must never eat the first
    /// point — small-base cards (base-3 damage, base-3 glyph, base-1
    /// shove) gain at least +1 flat from point one.
    #[test]
    fn small_base_cards_gain_from_first_point() {
        use crate::world::character::{SpellEffect, Spellcard};
        use crate::world::grid::AoeShape;
        let base = KitSpec {
            spellcards: vec![
                Spellcard {
                    name: "nub".into(),
                    ap_cost: 2,
                    range: 1,
                    aoe: AoeShape::Single,
                    effect: SpellEffect::Damage(3),
                },
                Spellcard {
                    name: "shove".into(),
                    ap_cost: 2,
                    range: 1,
                    aoe: AoeShape::Single,
                    effect: SpellEffect::Push(1),
                },
                Spellcard {
                    name: "mist".into(),
                    ap_cost: 2,
                    range: 5,
                    aoe: AoeShape::Radius(1),
                    effect: SpellEffect::Glyph {
                        damage: 3,
                        duration: 3,
                    },
                },
            ],
            budgets: (7, 5),
        };
        let mut one = std::collections::HashMap::new();
        for i in 0..3u32 {
            one.insert(i, 1u32);
        }
        let built = apply_spell_points(base.clone(), &one);
        assert_eq!(
            built.spellcards[0].effect,
            SpellEffect::Damage(4),
            "base-3 damage gains +1 from the first point"
        );
        assert_eq!(
            built.spellcards[1].effect,
            SpellEffect::Push(2),
            "base-1 shove gains +1 from the first point (rounded up)"
        );
        assert_eq!(
            built.spellcards[2].effect,
            SpellEffect::Glyph {
                damage: 4,
                duration: 3,
            },
            "base-3 glyph gains +1 from the first point"
        );
        // One point is below the tax threshold — costs unchanged.
        for (b, k) in base.spellcards.iter().zip(built.spellcards.iter()) {
            assert_eq!(b.ap_cost, k.ap_cost, "no tax below 4 points");
        }
    }

    /// #316 acceptance 2: per-point value is normalized — Damage, Drain,
    /// and Glyph share one rate, so Glyph is no longer the strictly
    /// dominant max-out at the same AP tax.
    #[test]
    fn per_point_value_is_normalized_across_card_types() {
        use crate::world::character::{SpellEffect, Spellcard};
        use crate::world::grid::AoeShape;
        let mk = |effect| Spellcard {
            name: "t".into(),
            ap_cost: 2,
            range: 3,
            aoe: AoeShape::Single,
            effect,
        };
        let base = KitSpec {
            spellcards: vec![
                mk(SpellEffect::Damage(10)),
                mk(SpellEffect::Drain(10)),
                mk(SpellEffect::Glyph {
                    damage: 10,
                    duration: 2,
                }),
            ],
            budgets: (7, 5),
        };
        let mut build = std::collections::HashMap::new();
        for i in 0..3u32 {
            build.insert(i, 5u32);
        }
        let built = apply_spell_points(base, &build);
        assert_eq!(built.spellcards[0].effect, SpellEffect::Damage(15));
        assert_eq!(built.spellcards[1].effect, SpellEffect::Drain(15));
        assert_eq!(
            built.spellcards[2].effect,
            SpellEffect::Glyph {
                damage: 15,
                duration: 2,
            },
            "same base, same points, same bonus across card types (it33 rate +7%/pt, min +1/pt floor)"
        );
        // Maxed scalable cards still pay the tax (only Freeze is exempt);
        // the 5-point cap pays the progressive +2 AP total (it33 panel).
        for k in &built.spellcards {
            assert_eq!(k.ap_cost, 4, "5-point cap tax = +2 AP on scalable cards");
        }
    }

    // ---- #401 declared-kit resolution ----

    #[test]
    fn declared_kit_empty_falls_back_to_tier_default() {
        let dflt = crate::world::sim::kit_for_tier(crate::world::REIMU, 3);
        let resolved = resolve_declared_kit(crate::world::REIMU, 3, &[]).expect("empty = default");
        assert_eq!(resolved, dflt);
    }

    #[test]
    fn declared_kit_subset_keeps_table_order_and_budget() {
        use crate::world::character::spellcards_for_class;
        let table = spellcards_for_class(crate::world::REIMU);
        assert!(
            table.len() >= 4,
            "Reimu carries 4 cards; cap 3 leaves a choice"
        );
        // Declare the LAST three — order in the wire list must not matter.
        let mut names: Vec<String> = table[1..].iter().map(|c| c.name.to_string()).collect();
        names.reverse();
        let kit = resolve_declared_kit(crate::world::REIMU, 3, &names).expect("valid subset");
        let expected: Vec<_> = table[1..].to_vec();
        assert_eq!(
            kit.spellcards, expected,
            "declared subset must land in class-table order (index-keyed builds)"
        );
        assert_eq!(
            kit.budgets,
            crate::world::sim::kit_for_tier(crate::world::REIMU, 3).budgets,
            "declaration never changes the tier budget"
        );
    }

    #[test]
    fn kit_tier_for_level_matches_sheet_gates() {
        // #401: the client picker derives the cap from GetProgress's level
        // with the SAME mapping the server's sheet.kit_tier uses.
        assert_eq!(kit_tier_for_level(0), 1);
        assert_eq!(kit_tier_for_level(1), 1);
        assert_eq!(kit_tier_for_level(2), 1);
        assert_eq!(kit_tier_for_level(3), 2);
        assert_eq!(kit_tier_for_level(4), 2);
        assert_eq!(kit_tier_for_level(5), 3);
        assert_eq!(kit_tier_for_level(60), 3);
    }

    #[test]
    fn declared_kit_rejects_unknown_duplicate_and_wrong_count() {
        let table = crate::world::character::spellcards_for_class(crate::world::REIMU);
        let cap = tier_card_cap(crate::world::REIMU, 3);
        assert_eq!(cap, 3);

        let unknown = resolve_declared_kit(
            crate::world::REIMU,
            3,
            &["Master Spark".into(), "x".into(), "y".into()],
        );
        assert_eq!(
            unknown,
            Err(DeclaredKitError::UnknownCard {
                name: "Master Spark".into()
            }),
            "Marisa's card is not Reimu's"
        );

        let dup = vec![table[0].name.to_string(); 3];
        assert_eq!(
            resolve_declared_kit(crate::world::REIMU, 3, &dup),
            Err(DeclaredKitError::Duplicate {
                name: table[0].name.to_string()
            })
        );

        let short = vec![table[0].name.to_string(), table[1].name.to_string()];
        assert_eq!(
            resolve_declared_kit(crate::world::REIMU, 3, &short),
            Err(DeclaredKitError::TooFew { got: 2, cap: 3 })
        );

        let long: Vec<String> = table.iter().map(|c| c.name.to_string()).collect();
        assert_eq!(
            resolve_declared_kit(crate::world::REIMU, 3, &long),
            Err(DeclaredKitError::TooMany { got: 4, cap: 3 })
        );
    }

    #[test]
    fn declared_kit_full_table_class_has_no_choice_at_cap() {
        // Marisa's table is exactly 3 cards — the cap leaves nothing to
        // choose; declaring all three resolves to the default kit.
        let table = crate::world::character::spellcards_for_class(crate::world::MARISA);
        assert_eq!(table.len(), 3);
        let names: Vec<String> = table.iter().map(|c| c.name.to_string()).collect();
        let kit = resolve_declared_kit(crate::world::MARISA, 3, &names).expect("full table");
        assert_eq!(
            kit,
            crate::world::sim::kit_for_tier(crate::world::MARISA, 3)
        );
    }
}
