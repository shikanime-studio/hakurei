# Hakurei Tactical Battler — Playtester Satisfaction Review

**Reviewer role:** The Playtester Advocate (player felt-experience only)
**Basis:** match telemetry dossier — one observed match + session secondary
data. No source-material knowledge assumed.

---

## 1. Emotional Curve

- **Opening (t0–~t15): tension HIGH.** The standout beat is the opening betrayal
  — Red-A opens fire on its nominal partner Red-B because "their alliance was
  never registered." That's a gut-punch hook; I sat up. Two long-range artillery
  duel lines cross the grid, and both Blues full-sprint 7 points across the map.
  This is the only stretch that felt like a game was happening.
- **Midgame (the frozen heart, ~20+ ticks): tension DEAD FLAT.** Blue-1's area
  attack freezes all four characters — _including itself and its teammate_ — and
  for the next 10 rounds every turn is literally "stand there, 0 energy, pass."
  Thaw, one round of A-vs-B potshots, then a **second** full-field freeze and
  another 10 silent rounds. Half the runtime is nobody doing anything. This is
  where the session stops feeling like a match and starts feeling like a
  screensaver.
- **Climax (t~60–72): brief spike, then whiplash.** Red-A's 10th hit finally
  melts Red-B — a genuine grind payoff. Red-A sprints to the Blues and trades
  blows — real tension returns for ~4 ticks. Then Blue-2 panics and freezes
  itself + Red-A, and Blue-1 (un-frozen) lands the killing blow. The ending
  lands as a weird stutter: a tiny spike of action, then a cheap-feeling finish.

**Net:** a great first 15 ticks, a dead middle, a stuttering finish. The curve
looks like a shark fin followed by a flat line.

## 2. Pacing Audit

- **30 of 72 ticks = ~42% of the match was a global standstill.** The dossier's
  own words: "Half the match runtime is nobody doing anything."
- Quantifying my boredom as a spectator: I'm engaged through the opening
  (~t0–15). By the first 10-round freeze I'm checking my phone by ~t20. The thaw
  at ~t30 gives me false hope, then the **second** freeze by ~t35 kills it —
  that's my quit point. I'd have alt-tabbed out around t38 and never come back.
  As a player, being forced to "pass" for 20 of my own turns with 0 energy is
  not a decision space, it's a loading screen with extra steps.
- **Script-boredom vs game-boredom split:** The pilots were simple scripts
  repeating 3 casts/turn, so some repetition is the pilot's fault — I'll grant
  that. But the 20+ frozen ticks are **not** the pilot's fault. No script chose
  to stand still for 10 rounds; the game mechanically locked everyone out. That
  dead air is 100% on the system, and it's the single biggest felt-experience
  problem. The "repetition" of casts I discount; the "silence" I cannot.

## 3. Decision Richness

- The dossier notes "the same starting resources each turn" — energy refills,
  same kit. So on any given turn a unit's _menu_ looked identical. The only real
  branch points were: (a) Red-A's betrayal choice at t0, (b) the Blues'
  sprint-vs-shoot decision, (c) Red-A's post-kill sprint to the Blues, (d)
  Blue-2's panic-freeze.
- Was there a clever play the pilots missed? Almost certainly — a human would
  never have cast a full-field freeze that also locks their own team, or a
  self-freeze panic. The SYSTEM _allowed_ those as valid moves, which is the
  tell: the freeze tool has no guardrails, so the "decision" it offers is a
  trap, not a choice. With everyone reset to identical resources every turn and
  a lockdown mechanic on the board, meaningful divergence per turn was near
  zero. The game offered the _appearance_ of decisions and then removed the
  ability to act on them.
- **Caveat:** Because the pilots were dumb scripts, I can't fully separate "the
  game gave no real choices" from "the script couldn't see the choices." But the
  freeze-lock is unambiguous: no agent of any intelligence could act during
  those rounds. Decision richness during frozen ticks = zero, game's fault.
  During active ticks = thin but real.

## 4. Fairness & Clarity — What Makes Me Distrust First

Three issues; here's my ranking of what erodes trust fastest:

1. **The unregistered alliance (teammates fighting each other).** This is the
   most corrosive because it's _invisible_. You set up a 2v2, the board looks
   like 2v2, but one side was secretly a 1v1v2. A player can't read the board to
   know who's actually on their side. That's not just unfair, it's unreadable —
   I'd stop trusting my own eyes on turn one. **This is the first thing that
   would make me distrust the game.**
2. **The 100%-win-rate faction.** Blues won every recorded match today. That
   screams imbalance — either the faction or the maps are skewed. I'd distrust
   the competitive layer immediately after match two.
3. **The no-winner map (936 ticks, referee turn-limit).** A map that literally
   cannot produce a result is a stalemate trap. Bad, but at least it's a
   _visible_ failure (you can see nothing's happening) rather than a hidden one.

The alliance bug is worst because it poisons clarity at the root: you can't even
trust the team rosters.

## 5. The Ending

Red-A, freshly victorious over its ex-partner, charges the Blues, trades a few
blows — and then dies frozen, unable to act, to Blue-1, because Blue-2 (Blue-1's
ally) panicked and froze _itself and Red-A_.

- **Satisfying?** A little — the rampaging traitor gets shut down.
- **Absurd?** Absolutely — the winning faction's decisive blow was a
  self-inflicted freeze by the _other_ Blue, and the actual killer wasn't even
  the one who set it up. It rewards a panic button.
- **Verdict: absurd AND satisfying, but leaning absurd.** It feels like the
  match didn't get won so much as it ran out of ways to keep going. There's no
  clean "outplayed you" moment — just "you got stuck and we happened to be the
  ones not stuck."

## 6. Overall Satisfaction — 3/10

**Justification:** The engine deserves real credit — 0 rejections, 0 crashes,
clean start-to-death log, every command accepted. The bones are healthy. But
felt experience is built on what the player _feels_, and what I felt was: a
sharp opening, then 20+ rounds of enforced silence, then a gimmick finish. A 42%
standstill rate is disqualifying for a "tactical" battler, and the unseen
alliance quirk means I can't trust the board I'm looking at. The 100% faction
win-rate and the 936-tick no-result map confirm the systems around the core are
shaky.

**Single highest-leverage improvement:** Kill the dead air at the source — make
the freeze mechanic self-limiting (no freezing your own caster/allies,
single-target or heavy energy cost + hard duration cap) AND add
escalation/sudden-death so a match can never silently tread water for 10+
rounds. That one fix reclaims ~half the runtime and forces every turn to mean
something. (Registering alliances clearly is a close second and should ship
alongside it.)

**Would I watch a second match?** Only if the freeze dead-air is fixed — the
betrayal hook and clean engine earned it one more look, but as-is I'd bail at
the second freeze every time.

---

**One-sentence verdict:** A technically flawless engine wrapped around a match
that spends half its life frozen in place and can't be trusted to tell you who's
even on your team is not a game I'd sit through twice.
