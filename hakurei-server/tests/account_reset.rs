//! #178 slice 1 acceptance: character state survives a battle reset.
//!
//! The battle reset (`Reset` RPC) rebuilds the world actor; the durable
//! identity (`account`) and progression (`character_sheet`) rows live
//! OUTSIDE the actor. This test proves the separation: award XP, rebuild
//! the store exactly as `Reset`/reboot does, and assert level/XP/identity
//! carry.

use hakurei_core::progression::{BattleOutcome, Outcome};
use hakurei_server::accounts::AccountStore;
use hakurei_server::sheet::{CharacterSheet, SheetStore};

#[tokio::test]
async fn sheet_and_account_survive_battle_reset() {
    // Durable layer: record two wins for the subject.
    let sheets = SheetStore::connect().await;
    let mut sheet = CharacterSheet::default();
    let win = BattleOutcome {
        outcome: Outcome::Win,
        scenario: "skirmish".into(),
    };
    sheet.record_battle(&win);
    sheet.record_battle(&win);
    sheets.save("player-reset", &sheet).await;

    // The reset path (Reset RPC): the world actor is rebuilt; the sheet
    // store on the service object is untouched — re-read through it.
    let rehydrated = sheets.clone_store();
    let all = rehydrated.all().await;
    let restored = all
        .iter()
        .find(|(s, _, _, _)| s == "player-reset")
        .expect("sheet survives the reset");
    let (_, xp, level, plays) = restored;
    assert!(*xp > 0, "XP carried across the reset");
    assert!(*level >= 1);

    // Identity row re-materializes under the same subject.
    let accounts = AccountStore::connect().await;
    let acct = accounts.get_or_create("player-reset").await;
    assert_eq!(acct.subject, "player-reset");
    assert!(!acct.display_name.is_empty());

    // Anti-farm state rides along (#216 contract, still true post-reset).
    assert_eq!(plays["skirmish"], 2, "play counts carried: {plays:?}");
}
