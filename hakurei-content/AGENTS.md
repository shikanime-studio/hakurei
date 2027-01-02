# hakurei-content

What there is in Gensokyo: the land, its places, people, duels, items and
errands. It also reads the packs, and checks that all of it fits together.

Read the `AGENTS.md` of the root first, and
[the skill `add-content`](../.agents/skills/add-content/SKILL.md).

```sh
cargo clippy -p hakurei-content --all-targets
cargo test -p hakurei-content
```

## Where things are

| Path | What |
| --- | --- |
| `src/zones.rs` | the regions, drawn by hand, and their places |
| `src/land.rs` | joins them into one map, and grows the country between |
| `src/scenarios.rs` | the duels that come with the game |
| `src/residents.rs` | the cards of opponents who come with the game |
| `src/boss_attachments.rs` | the later hands of bosses, and their counters |
| `src/tier_scaling.rs` | how enemies grow with the level of the player |
| `src/items.rs`, `src/errand.rs`, `src/contest.rs`, `src/incident.rs` | what to collect and to do |
| `src/pack.rs` | reads one pack. The format is its types |
| `src/catalog.rs` | joins all packs with the rest, and checks the whole |

## Careful

- Most new content is a file in `packs`, and no change here.
- Server and game each grow the land by themselves: use integers only in
  `src/land.rs`.
- The game has to work without any pack. Nothing here may need one.
- What has an `id` or a `class` is saved with players. It never changes.
