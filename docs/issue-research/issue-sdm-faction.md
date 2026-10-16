## Goal

Give the Scarlet Devil Mansion its own faction instead of borrowing
FACTION_MOUNTAIN, so chapter antagonists match canon (lore-critic it1+it2
finding: "correctly-costumed villains on the wrong battlefield").

## Scope

1. New `FACTION_SDM` id in core's faction data with relations: Rival to Hakurei
   AND Forest; neutral-to-rival Mountain (canon: SDM is isolationist).
2. Re-point `scarlet_devil_mansion` scenario spawns (Remilia) to FACTION_SDM.
3. `is_player_team`-style helpers updated; campaign chapter 1 antagonist = SDM;
   Youkai Mountain reserved for TH10+ chapters (#80 plan).
4. Balance gate re-run: faction win tally must stay within bounds.

## Acceptance

SDM duel reads "Hakurei+Forest vs Scarlet Devil Mansion" in telemetry;
adversarial fuzz split stays even; population gate green.
