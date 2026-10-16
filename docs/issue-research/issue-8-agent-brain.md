## Problem

The scripted brain (`hakurei-agent` `DecidePolicy`) executes rote loops, not
decisions: `e0` burns `card#0` 3× every turn (t1,t2,t3; t13-t15; t33-t35;
t53-t55) with no card/target selection; the Cirnos spam Perfect Freeze without
evaluating their own blast footprint (self-freeze); after `e0` kills its mirror
at t52, neither Cirno redirects — `e0` walks in unopposed (t56-t57), trades,
gets frozen t69, dies t72. AI/Behavior critic scored 2/10. Distinct from closed

# 110 (mob-passivity): this brain is _active but dumb_. The idle 14.3%-18.6% per

tier (issue #49 driver stall) is the watchdog catching no-decision.

## Acceptance

- [ ] AoE/control card cast is gated: simulate blast, require >=1 enemy AND 0
      friendly locked; else attack lowest-HP in-range enemy or reposition.
- [ ] Brain selects among available cards by situation (enemy HP/range/status),
      not a hardcoded index.
- [ ] After a state change (ally death, 1vN), brain re-targets instead of
      continuing cadence.
- [ ] In-process sim on skirmish: scripted brain shows card variance and never
      self-freezes.
- [ ] Idle-tick fraction per tier drops below 10% (brain makes a decision each
      turn).

## References

- Beat sheet: `C:/Users/shika/beat-sheet.txt` (rote casting t1-t3/t13-t15;
  self-freeze t21/t27; no redirect t52-t72)
- Engine notes: `hakurei-engine-notes.md` (#49 driver stall; daemon idle
  watchdog)
