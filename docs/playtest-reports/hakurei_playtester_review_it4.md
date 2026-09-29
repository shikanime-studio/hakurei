# Hakurei Playtester Review — Iteration 4 (Corrected Re-Score)

## Context / Why this re-score exists

it3 scored **4/10**. Two of the heaviest deductions were harness artifacts, not
game faults, and are now fixed:

- `phase_reach=0` — the gate never _witnessed_ Remilia escalate, so the "boss
  never escalates" read was a measurement bug. Corrected it4 data shows
  `phase_reach=2` on **every tier**.
- `0-margin` stalls in the long cells — a metric bug. The 125–138t cells
  actually resolve **decisively via sudden-death #65**; there was never a true
  stall.

This re-score judges the corrected it4 dossier, not the broken harness output.

---

## 1. Does the now-witnessed boss escalation fix the "hollow climax" complaint?

**Yes — decisively.** With `phase_reach=2` recorded on every tier, Remilia
demonstrably shifts phases mid-duel. The it3 "hollow climax" complaint was a
_direct consequence_ of the gate never seeing escalation; that artifact is gone.
The duel now has a visible, escalating boss arc, which is the single most
important correction in the build. The climax is no longer hollow.

---

## 2. Is flat 81.2% with 2 lead-changes/match "static", and are the long cells a real pacing problem?

**Acceptable, not static — and the long cells are NOT a real pacing problem.**

- The flat **81.2%** win rate across L1/L3/L7 looks uniform on paper, but **2
  lead-changes per match** means the player is not steamrolling — there is
  genuine back-and-forth before the win. "Flat win rate + frequent lead swaps"
  reads as _consistent but contested_, not _static_.
- The **125–138t cells resolving via sudden-death #65** confirm the old
  "0-margin stall" was purely a metric bug. Decisive resolution at that length
  is fine pacing, not dead air.
- Difficulty differentiation is actually healthy: skirmish **100%**, misty_lake
  **100%**, SDM **50%**, bamboo **75%** (3/12 lose). The spread proves scenario
  tuning is doing real work.
- One mild inversion worth a glance: **L7 resolves faster at 66t than L1 at
  68t** — a harder tier ending sooner. Likely fine (higher tiers may run more
  aggressive AI), but verify it isn't the AI over-committing.

---

## 3. Scores, citations, verdict

**Numbers cited (≥2):** `phase_reach=2` (every tier), **81.2%** flat win rate
L1/L3/L7, **66t** (L7) vs **68t** (L1), SDM **50%**, **2** lead-changes/match,
sudden-death **#65**.

- **Satisfaction: 7/10** (up from 4/10; the critical hollow-climax complaint is
  resolved and pacing resolves cleanly).
- **Top fix:** boss phase escalation (`phase_reach=2`) — directly retires the
  hollow-climax complaint and gives the duel a real arc.
- **Scripted-vs-human boredom flag (mild):** The two **100%** scenarios
  (skirmish, misty_lake) have zero outcome variance — against a human those
  would swing, so as scripted they risk feeling pre-decided. SDM's **50%**
  coin-flip is the only scenario with real tension. Recommend injecting a little
  more variance / teeth into the 100% scenarios so the scripted opponent stops
  reading as on-rails; everything else is engaging.
- **One-sentence verdict:** With the harness bugs corrected, it4 is a solid 7/10
  — the boss now escalates into a real climax and the long cells resolve
  decisively, but the two 100% scenarios need tension tuning before the scripted
  opponent stops feeling on-rails.
