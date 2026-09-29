# Game-Satisfaction Review: _hakurei_ (Tactical Grid Battler)

## Filed by **The Touhou Lore Critic** — shrine-wire regular, EoSD survivor, and a fan who owns every printed spellcard guide

Look, I went in _wanting_ to love this. A Touhou tactical battler on an
isometric grid with AP/MP budgets, Dofus-style? That's a genre marriage I've
daydreamed about during slow Summer Comiket lines. And the bones are _right
there_ — the spell names, the vibes, the faction flavor. But after watching one
full skirmish of telemetry (72 ticks, Mountain won, and I use the word "watched"
generously because a third of it was frozen) I have notes. Discerning notes. The
kind Reimu would give you before exorcising your balance sheet.

---

## 1. Character Fidelity — the kits _almost_ sing

Let me give credit where ZUN would nod approvingly:

- **Reimu Hakurei** — Yin-Yang Orb theme is correctly the spine of her kit.
  _Dream Seal_ (3AP, range 4, 10 dmg) reads like a sealing ofuda thrown at a
  misbehaving spirit; _Yin Orb_ as a radius-1 AoE is the orb rebound;
  _Evil-Expelling_ (cross AoE, 12 dmg) is _perfect_ for the shrine maiden who
  literally expels evil for a living. HP 100 and a 10AP/6MP budget feel
  appropriately "balanced protagonist." **One grip:** where are the homing
  needles? Reimu's signature is the homing amulet/needle barrage, and there
  isn't a single tracking projectile in her three spells. A fan notices.

- **Marisa Kirisame** — _this_ is the best-adapted kit in the roster. _Master
  Spark_ (5AP, range 6, **CROSS AoE**, 15 dmg) is unmistakably her — that
  horizontal laser barrage translated into a cross-shaped grid laser is
  inspired. Pairing _Love Sign_ (3AP, 9 dmg) with _Master Spark_ even mirrors
  how "Love Sign 'Master Spark'" nests in canon. _Stars_ (radius-1, 7 dmg)
  carries her star-magic identity. The "ordinary magician" who outsources her
  power to borrowed grimoires is _right there_. Chef's kiss, no notes.

- **Cirno** — the "baka" ice fairy who is, per her own spinoff, the _strongest
  in Gensokyo_. _Perfect Freeze_ (FREEZE status), _Icicle Fall_ (range 5, 8 dmg
  — actual danmaku name), _Cold Sign_ (cross, 6 dmg). All three are her real
  spellcards. For a stage-1 boss given her own game, the respect is earned.
  **But** (and this is a big "but," see §4) the kit's marquee spell is a loaded
  gun pointed at her own feet.

- **Remilia Scarlet** — the Scarlet Devil herself, delivered as an SDM boss at
  HP 300 with a 13AP/4MP war-chest. _Fate Steal_ (drain = damage + half
  lifesteal) and _Vampire Bite_ (radius-1 drain 10) nail the vampire fantasy;
  _Scarlet Needle_ is a genuine spellcard. My complaint is thematic thinness:
  Remilia's actual _thing_ is **fate manipulation and the crimson moon**, not
  just "I bite you and heal." Calling a drain "Fate Steal" without any
  fate-flavored mechanic (redirected turn order? stolen AP?) is a missed
  opportunity. The vampire half lands; the "devil of fate" half is a name on a
  lifesteal.

**Verdict on fidelity:** 7/10. The names and the _shapes_ of the kits are
loving. The missing homing needles and the undercooked fate-theme keep it from
reverent.

---

## 2. Spellcard Authenticity — names yes, _culture_ no

The spellcard _names_ are pulled straight from the source — Master Spark, Love
Sign, Icicle Fall, Scarlet Needle, Perfect Freeze. A newcomer would learn real
danmaku vocabulary. That's worth praising loudly.

But here's the discerning-fan caveat: **there is no Spell Card system.** In
Touhou, a "spellcard" isn't just a renamed cooldown — it's a _declared_,
limited, theatrical attack used in distinct phases, complete with flowery
dual-language titles (_Magic Sign "Master Spark"_), spellcard-practice framing,
and the sacred etiquette of "I declare this spellcard." None of that ceremony
survives the translation to AP/MP tactical combat. No Last Word, no bomb, no
declaration UI, no phase-gated "now I unleash my card" moment.

And the genre itself trades away the franchise's _signature_: the bullet-hell
**choreography** of patterned dodging. I accept that a Dofus-style grid game
can't replicate curtain-of-death dodging — that's an honest genre compromise,
not a sin. What I _can't_ forgive is that the translation leans entirely on
names and shapes and drops the _ritual_. A loving adaptation would at least let
you "declare" a Master Spark with its title flashing. As shipped, these are
stat-blocks wearing spellcard Halloween costumes.

**Mechanics-as-flavor wins:** Master Spark's cross-laser, Icicle Fall's ranged
"falling" strike, and the FREEZE status on Perfect Freeze are genuinely good
flavor-to-mechanic translations. The drain-on-Remilia vampirism is too.

---

## 3. Faction & Relationship Faithfulness — the match I watched _betrayed Gensokyo_

This is where I stop being generous. **This is lore heresy, and I will die on
this hill.**

The scenario _'skirmish'_ is **DESCRIBED** as: _"2v2: Hakurei + Forest of Magic
vs two Youkai Mountain Cirnos"_ — lineups listed as **Reimu(Hakurei) +
Marisa(Forest) vs Cirno + Cirno(Mountain)**.

Read that again. The stated scenario is Reimu and Marisa on the **same team**
against two Cirnos. But the engine shipped with **Hakurei declaring no
relations**, **no allies declared anywhere**, and Forest/ Mountain as rivals. So
when the match ran, the engine treated Reimu and Marisa as **non-allied**, and
the telemetry shows exactly the crime you'd fear:

- **t1–t3:** Reimu opens by casting _Dream Seal_ **THREE times** — at adjacent
  tile (1,1) — hitting **MARISA** for 10 each. She unloaded her opener on her
  own partner.
- **t5–t7:** Marisa answers with _Love Sign_ x3 back at Reimu (9 each). They're
  now in a mutual beatdown.
- **t13–t19:** A _second_ identical exchange — Reimu 3× Dream Seal on Marisa,
  Marisa 3× Love Sign on Reimu.
- **t52–53:** Reimu **finally kills Marisa** (third Dream Seal that turn:
  `DEATH e1`).

**Reimu Hakurei murdered Marisa Kirisame.** The two people in all of Gensokyo
who _solve incidents together_ — the shrine maiden and her reliable (if
property-thieving) magician best friend — spent 53 ticks trying to kill each
other because the scenario text said "2v2" but the alliance table said "everyone
is everyone's enemy." In canon, Reimu and Marisa are the franchise's central
partnership; they bicker, Marisa borrows Reimu's stuff without asking, but they
_never_ cross blades as foes. Watching Reimu delete Marisa is like watching a
Superman-vs-Lois deathmatch because someone forgot to tick the "married" box.

The fix is not subtle: the scenario's stated lineup **must** be honored by the
alliance graph. "Reimu + Marisa vs two Cirnos" means Hakurei and Forest are
**allied** for that match. The dossier even admits the contradiction — the
description says 2v2, the reality says Reimu kills Marisa, and the critic is
asked "does that bother you?" **Yes. Violently.** This is the single biggest
faithfulness failure in the build, and it's not a flavor nitpick — it's the game
actively telling the franchise's central friendship to drop dead.

(Separately: across _every_ recorded run today, **faction Mountain won 100% of
matches** — including Remilia-as-Mountain-boss steamrolling in 46 ticks at
scarlet_devil_mansion. When one faction never loses, the "rivalry" framing is
decorative.)

---

## 4. The Perfect Freeze Moment — flavor win, mechanical _disaster_

Oh, Cirno. My baka queen. Let me separate the meme from the malfunction.

**The flavor:** Cirno freezing the _entire battlefield_ is _peak_ "strongest in
Gensokyo" energy. The fairy who in canon declares herself the most powerful
being alive, casually entombing everyone in ice — that's the joke and the legend
at once. As a _moment_, it's glorious.

**The mechanic — a catastrophe:**

- **t21:** Cirno casts _Perfect Freeze_. Telemetry:
  `FREEZE e0, FREEZE e3, FREEZE e1, FREEZE e2` — **all four entities**,
  including **Cirno herself (e3)** and **her own ally (e2)**.
- **t22–t31:** **TEN consecutive ticks** where every entity's turn starts
  `ap=0 mp=0` and passes. _Nothing happens for ten turns._
- **t41:** Cirno freezes **EVERYONE again.** Another ~10 dead ticks (t42–t51).

So in a 72-tick match, **~20 ticks — nearly a third — were a total frozen
standstill** because the spell has **no self-immunity, no ally-immunity, and no
targeting filter.** A "tactical" AoE that catches the caster and her teammate
and produces ten turns of collective time-out is not a spell; it's a self-stun
nuke with extra steps. The comedic image of Cirno being too "baka" to not freeze
herself is _funny_, but in a tactics game it's a bug wearing a punchline. The
second cast (t41) freezing her own ally _again_ proves it isn't even a one-off —
the spell is just unconditionally omnidirectional.

For contrast: a faithful _and_ functional Perfect Freeze would immobilize
_enemies_ in a radius while leaving Cirno and her side able to act (or at
minimum exempt the caster). As shipped, it's the most damaging thing in the
match to the _match's own pacing_.

---

## 5. Satisfaction — my honest fan score

I wanted to rate the kits. I have to rate the _experience_. And the experience I
was handed was: a loving character roster, then a 53-tick fratricide between the
franchise's best friends, then two separate ten-turn-long group naps, then the
"strongest fairy" winning by default because everyone else froze themselves. And
the meta told me Mountain wins **100%** of every match and that _misty_lake_
**hit the 200-turn cap at tick 936** — a map that "previously resolved" now
just… stalls out in flaky deadlock. That's not a game with balance; that's a
simulation with a favorite faction and a hangover.

**Score: 3 / 10.** (The character kits alone are a 7; the scenario integrity is
a 1; the self-freeze is a 0; the balance/stall is a 2. The average is unkind,
and it should be.)

**The ONE change that would most raise my satisfaction:** Honor the scenario's
stated lineups with a proper **alliance graph** — declare Hakurei + Forest of
Magic _allied_ in the skirmish so Reimu and Marisa fight the Cirnos _together_
instead of committing franchise canonicide — **and** give _Perfect Freeze_ a
self/ally-immunity (or a targeting filter) so Cirno stops freezing her own side
for ten turns at a time. Fix those two and the game stops betraying its own
source material and starts playing like the tactical Touhou battler it clearly
_wants_ to be.

---

### Verdict

_For all its loving spellcard names, hakurei spends more ticks frozen in
self-inflicted time-outs than it spends honoring Gensokyo — fix the alliances
and the self-freeze, and it might finally earn the shrine maiden's blessing._
