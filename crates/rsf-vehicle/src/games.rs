//! Mounted games: `BaseCardGameEntity` (poker/blackjack tables), `CardGamePlayerStorage`,
//! `BaseArcadeMachine`'s save. Controllers and storage entities are the engine's ([`EntityEnv`]).

use crate::entity::EntityEnv;

/// `ItemManager.Items.Scrap.itemid` (item definition `scrap`).
pub const SCRAP_ITEM_ID: i32 = -932_201_673;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardGameOption {
    #[default]
    TexasHoldEm,
    Blackjack,
}

/// `BaseCardGameEntity.GetGameController`'s new controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Controller {
    TexasHoldEm,
    Blackjack,
}

/// port: BaseCardGameEntity.PlayerStorageInfo.GetStorage()
pub fn player_storage(env: &mut dyn EntityEnv, storage_uid: u64) -> Option<u64> {
    env.entity_ref(storage_uid, "CardGamePlayerStorage")
}

/// port: BaseCardGameEntity.GetPot()
pub fn get_pot(env: &mut dyn EntityEnv, pot_uid: u64) -> Option<u64> {
    env.entity_ref(pot_uid, "StorageContainer")
}

/// port: BaseCardGameEntity.get_ScrapItemID()
pub fn scrap_item_id() -> i32 {
    SCRAP_ITEM_ID
}

/// port: BaseCardGameEntity.GetGameController()
pub fn game_controller(disposed: bool, option: CardGameOption) -> Option<Controller> {
    if disposed {
        return None;
    }
    Some(match option {
        CardGameOption::Blackjack => Controller::Blackjack,
        CardGameOption::TexasHoldEm => Controller::TexasHoldEm,
    })
}

/// port: BaseCardGameEntity.Save(SaveInfo) — `cardGame.potRef`, and whether `_gameCont?.Save`
/// writes the controller's state (a network save of a linked table).
pub fn card_game_save(pot_uid: u64, for_disk: bool, storage_linked: bool, has_controller: bool) -> (u64, bool) {
    (pot_uid, !for_disk && storage_linked && has_controller)
}

/// port: CardGamePlayerStorage.SetCardTable(BaseCardGameEntity) — `cardTableRef.Set(table)`: its uid.
pub fn set_card_table(card_table_ref: &mut u64, table_uid: u64) {
    *card_table_ref = table_uid;
}

/// `BaseArcadeMachine.ScoreEntry`
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScoreEntry {
    pub player_id: u64,
    pub score: i32,
    pub display_name: String,
}

/// port: BaseArcadeMachine.Save(SaveInfo) — `arcadeMachine.scores`, a copy in order.
pub fn arcade_save(scores: &[ScoreEntry]) -> Vec<ScoreEntry> {
    scores.to_vec()
}
