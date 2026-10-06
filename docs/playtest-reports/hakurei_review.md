# Game-Satisfaction Review: *hakurei* (Tactical Grid Battler)
### Filed by **The Touhou Lore Critic** — shrine-wire regular, EoSD survivor, and a fan who owns every printed spellcard guide

Look, I went in *wanting* to love this. A Touhou tactical battler on an isometric grid with AP/MP budgets, Dofus-style? That's a genre marriage I've daydreamed about during slow Summer Comiket lines. And the bones are *right there* — the spell names, the vibes, the faction flavor. But after watching one full skirmish of telemetry (72 ticks, Mountain won, and I use the word "watched" generously because a third of it was frozen) I have notes. Discerning notes. The kind Reimu would give you before exorcising your balance sheet.

---

## 1. Character Fidelity — the kits *almost* sing

Let me give credit where ZUN would nod approvingly:

- **Reimu Hakurei** — Yin-Yang Orb theme is correctly the spine of her kit. *Dream Seal* (3AP, range 4, 10 dmg) reads like a sealing ofuda thrown at a misbehaving spirit; *Yin Orb* as a radius-1 AoE is the orb rebound; *Evil-Expelling* (cross AoE, 12 dmg) is *perfect* for the shrine maiden who literally expels evil for a living. HP 100 and a 10AP/6MP budget feel appropriately "balanced protagonist." **One grip:** where are the homing needles? Reimu's signature is the homing amulet/needle barrage, and there isn't a single tracking projectile in her three spells. A fan notices.

- **Marisa Kirisame** — *this* is the best-adapted kit in the roster. *Master Spark* (5AP, range 6, **CROSS AoE**, 15 dmg) is unmistakably her — that horizontal laser barrage translated into a cross-shaped grid laser is inspired. Pairing *Love Sign* (3AP, 9 dmg) with *Master Spark* even mirrors how "Love Sign 'Master Spark'" nests in canon. *Stars* (radius-1, 7 dmg) carries her star-magic identity. The "ordinary magician" who outsources her power to borrowed grimoires is *right there*. Chef's kiss, no notes.

- **Cirno** — the "baka" ice fairy who is, per her own spinoff, the *strongest in Gensokyo*. *Perfect Freeze* (FREEZE status), *Icicle Fall* (range 5, 8 dmg — actual danmaku name), *Cold Sign* (cross, 6 dmg). All three are her real spellcards. For a stage-1 boss given her own game, the respect is earned. **But** (and this is a big "but," see §4) the kit's marquee spell is a loaded gun pointed at her own feet.

- **Remilia Scarlet** — the Scarlet Devil herself, delivered as an SDM boss at HP 300 with a 13AP/4MP war-chest. *Fate Steal* (drain = damage + half lifesteal) and *Vampire Bite* (radius-1 drain 10) nail the vampire fantasy; *Scarlet Needle* is a genuine spellcard. My complaint is thematic thinness: Remilia's actual *thing* is **fate manipulation and the crimson moon**, not just "I bite you and heal." Calling a drain "Fate Steal" without any fate-flavored mechanic (redirected turn order? stolen AP?) is a missed opportunity. The vampire half lands; the "devil of fate" half is a name on a lifesteal.

**Verdict on fidelity:** 7/10. The names and the *shapes* of the kits are loving. The missing homing needles and the undercooked fate-theme keep it from reverent.

---

## 2. Spellcard Authenticity — names yes, *culture* no

The spellcard *names* are pulled straight from the source — Master Spark, Love Sign, Icicle Fall, Scarlet Needle, Perfect Freeze. A newcomer would learn real danmaku vocabulary. That's worth praising loudly.

But here's the discerning-fan caveat: **there is no Spell Card system.** In Touhou, a "spellcard" isn't just a renamed cooldown — it's a *declared*, limited, theatrical attack used in distinct phases, complete with flowery dual-language titles (*Magic Sign "Master Spark"*), spellcard-practice framing, and the sacred etiquette of "I declare this spellcard." None of that ceremony survives the translation to AP/MP tactical combat. No Last Word, no bomb, no declaration UI, no phase-gated "now I unleash my card" moment.

And the genre itself trades away the franchise's *signature*: the bullet-hell **choreography** of patterned dodging. I accept that a Dofus-style grid game can't replicate curtain-of-death dodging — that's an honest genre compromise, not a sin. What I *can't* forgive is that the translation leans entirely on names and shapes and drops the *ritual*. A loving adaptation would at least let you "declare" a Master Spark with its title flashing. As shipped, these are stat-blocks wearing spellcard Halloween costumes.

**Mechanics-as-flavor wins:** Master Spark's cross-laser, Icicle Fall's ranged "falling" strike, and the FREEZE status on Perfect Freeze are genuinely good flavor-to-mechanic translations. The drain-on-Remilia vampirism is too.

---

## 3. Faction & Relationship Faithfulness — the match I watched *betrayed Gensokyo*

This is where I stop being generous. **This is lore heresy, and I will die on this hill.**

The scenario *'skirmish'* is **DESCRIBED** as: *"2v2: Hakurei + Forest of Magic vs two Youkai Mountain Cirnos"* — lineups listed as **Reimu(Hakurei) + Marisa(Forest) vs Cirno + Cirno(Mountain)**.

Read that again. The stated scenario is Reimu and Marisa on the **same team** against two Cirnos. But the engine shipped with **Hakurei declaring no relations**, **no allies declared anywhere**, and Forest/ Mountain as rivals. So when the match ran, the engine treated Reimu and Marisa as **non-allied**, and the telemetry shows exactly the crime you'd fear:

- **t1–t3:** Reimu opens by casting *Dream Seal* **THREE times** — at adjacent tile (1,1) — hitting **MARISA** for 10 each. She unloaded her opener on her own partner.
- **t5–t7:** Marisa answers with *Love Sign* x3 back at Reimu (9 each). They're now in a mutual beatdown.
- **t13–t19:** A *second* identical exchange — Reimu 3× Dream Seal on Marisa, Marisa 3× Love Sign on Reimu.
- **t52–53:** Reimu **finally kills Marisa** (third Dream Seal that turn: `DEATH e1`).

**Reimu Hakurei murdered Marisa Kirisame.** The two people in all of Gensokyo who *solve incidents together* — the shrine maiden and her reliable (if property-thieving) magician best friend — spent 53 ticks trying to kill each other because the scenario text said "2v2" but the alliance table said "everyone is everyone's enemy." In canon, Reimu and Marisa are the franchise's central partnership; they bicker, Marisa borrows Reimu's stuff without asking, but they *never* cross blades as foes. Watching Reimu delete Marisa is like watching a Superman-vs-Lois deathmatch because someone forgot to tick the "married" box.

The fix is not subtle: the scenario's stated lineup **must** be honored by the alliance graph. "Reimu + Marisa vs two Cirnos" means Hakurei and Forest are **allied** for that match. The dossier even admits the contradiction — the description says 2v2, the reality says Reimu kills Marisa, and the critic is asked "does that bother you?" **Yes. Violently.** This is the single biggest faithfulness failure in the build, and it's not a flavor nitpick — it's the game actively telling the franchise's central friendship to drop dead.

(Separately: across *every* recorded run today, **faction Mountain won 100% of matches** — including Remilia-as-Mountain-boss steamrolling in 46 ticks at scarlet_devil_mansion. When one faction never loses, the "rivalry" framing is decorative.)

---

## 4. The Perfect Freeze Moment — flavor win, mechanical *disaster*

Oh, Cirno. My baka queen. Let me separate the meme from the malfunction.

**The flavor:** Cirno freezing the *entire battlefield* is *peak* "strongest in Gensokyo" energy. The fairy who in canon declares herself the most powerful being alive, casually entombing everyone in ice — that's the joke and the legend at once. As a *moment*, it's glorious.

**The mechanic — a catastrophe:**
- **t21:** Cirno casts *Perfect Freeze*. Telemetry: `FREEZE e0, FREEZE e3, FREEZE e1, FREEZE e2` — **all four entities**, including **Cirno herself (e3)** and **her own ally (e2)**.
- **t22–t31:** **TEN consecutive ticks** where every entity's turn starts `ap=0 mp=0` and passes. *Nothing happens for ten turns.*
- **t41:** Cirno freezes **EVERYONE again.** Another ~10 dead ticks (t42–t51).

So in a 72-tick match, **~20 ticks — nearly a third — were a total frozen standstill** because the spell has **no self-immunity, no ally-immunity, and no targeting filter.** A "tactical" AoE that catches the caster and her teammate and produces ten turns of collective time-out is not a spell; it's a self-stun nuke with extra steps. The comedic image of Cirno being too "baka" to not freeze herself is *funny*, but in a tactics game it's a bug wearing a punchline. The second cast (t41) freezing her own ally *again* proves it isn't even a one-off — the spell is just unconditionally omnidirectional.

For contrast: a faithful *and* functional Perfect Freeze would immobilize *enemies* in a radius while leaving Cirno and her side able to act (or at minimum exempt the caster). As shipped, it's the most damaging thing in the match to the *match's own pacing*.

---

## 5. Satisfaction — my honest fan score

I wanted to rate the kits. I have to rate the *experience*. And the experience I was handed was: a loving character roster, then a 53-tick fratricide between the franchise's best friends, then two separate ten-turn-long group naps, then the "strongest fairy" winning by default because everyone else froze themselves. And the meta told me Mountain wins **100%** of every match and that *misty_lake* **hit the 200-turn cap at tick 936** — a map that "previously resolved" now just… stalls out in flaky deadlock. That's not a game with balance; that's a simulation with a favorite faction and a hangover.

**Score: 3 / 10.** (The character kits alone are a 7; the scenario integrity is a 1; the self-freeze is a 0; the balance/stall is a 2. The average is unkind, and it should be.)

**The ONE change that would most raise my satisfaction:** Honor the scenario's stated lineups with a proper **alliance graph** — declare Hakurei + Forest of Magic *allied* in the skirmish so Reimu and Marisa fight the Cirnos *together* instead of committing franchise canonicide — **and** give *Perfect Freeze* a self/ally-immunity (or a targeting filter) so Cirno stops freezing her own side for ten turns at a time. Fix those two and the game stops betraying its own source material and starts playing like the tactical Touhou battler it clearly *wants* to be.

---

### Verdict
*For all its loving spellcard names, hakurei spends more ticks frozen in self-inflicted time-outs than it spends honoring Gensokyo — fix the alliances and the self-freeze, and it might finally earn the shrine maiden's blessing.*
