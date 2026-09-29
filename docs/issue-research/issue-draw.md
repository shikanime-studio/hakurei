Critic-panel finding #3. A match can tread water forever: misty_lake ran to the
200-turn cap (tick 936) with NO winner this session, after previously resolving
at ~95 ticks — a stall flake with no draw-breaker anywhere in the loop. The
Tactician: "every mature tactics game has one — chess has the 50-move rule,
Kolizeum has tournament clocks." The Advocate: a visible stalemate trap.

## Acceptance criteria

- [ ] Sudden-death escalation exists: after N turns without any Damage/Died
      event (configurable, default e.g. 30), every entity takes escalating chip
      damage each turn until a winner emerges.
- [ ] The escalation state is observable in the event stream (new Event variant,
      serde-projection included so A2A peers see it).
- [ ] Turn-cap behavior becomes deterministic: a capped match resolves via
      escalation long before the cap under any scripted/random policy.
- [ ] Regression test: a no-damage stalemated world converges to a winner within
      bounded turns once escalation arms.
- [ ] Playtest harness: all 3 scenarios resolve (resolved: 3) across 5
      consecutive scripted runs and 2 random runs.

## References

- campaign.json (this session): misty_lake winner=null final_tick=936
- Prior session: same scenario resolved at tick 95 — nondeterminism source worth
  investigating alongside (seed handling).
