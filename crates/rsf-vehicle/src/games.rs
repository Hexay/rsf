//! Mounted games: `BaseCardGameEntity` (poker/blackjack tables), `CardGamePlayerStorage`,
//! `BaseArcadeMachine`'s save. Controllers and storage entities are the engine's ([`EntityEnv`]).

use crate::entity::EntityEnv;

pub trait GamesEnv: EntityEnv {
    /// A `CardGamePlayerStorage`'s `cardTableRef.uid`.
    fn card_table_ref(&mut self, storage: u64) -> &mut u64;
}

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

/// port: BaseCardGameEntity.get_GameController() — `_gameCont`, created on first use.
pub fn game_controller_cached(game_cont: &mut Option<Controller>, disposed: bool, option: CardGameOption) -> Option<Controller> {
    if game_cont.is_none() {
        *game_cont = game_controller(disposed, option);
    }
    *game_cont
}

/// The table's sub-entity prefabs and the seats' storage poses (`playerStoragePoints`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TablePrefabs {
    pub pot_prefab: String,
    pub player_storage_prefab: String,
    /// Each point's `storagePos` local `(position, rotation)`.
    pub storage_points: Vec<(crate::math::V3, crate::math::Quat)>,
}

/// port: BaseCardGameEntity.SpawnSubEntities() — the pot, then a storage per seat point (each its
/// uid into `storage_uids`), then `base_spawn_sub_entities`; the wrong-type error logs are not
/// ported.
pub fn spawn_sub_entities(env: &mut dyn GamesEnv, table: u64, p: &TablePrefabs, pot_uid: &mut u64, storage_uids: &mut [u64], storage_linked: &mut bool, base_spawn_sub_entities: impl FnOnce(&mut dyn GamesEnv)) {
    let e = env.create_entity(&p.pot_prefab, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
    if let Some(pot) = e.filter(|&e| env.is_a(e, "StorageContainer")) {
        env.set_parent_bone(pot, Some(table), 0, false, false);
        env.spawn(pot);
        *pot_uid = pot;
    }
    for (i, &(pos, rot)) in p.storage_points.iter().enumerate() {
        let e = env.create_entity(&p.player_storage_prefab, pos, rot);
        if let Some(s) = e.filter(|&e| env.is_a(e, "CardGamePlayerStorage")) {
            set_card_table(env.card_table_ref(s), table);
            env.set_parent_bone(s, Some(table), 0, false, false);
            env.spawn(s);
            if let Some(u) = storage_uids.get_mut(i) {
                *u = s;
            }
            *storage_linked = true;
        }
    }
    base_spawn_sub_entities(env);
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
