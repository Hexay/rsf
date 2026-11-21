//! `FishMount` (a StorageContainer showing one fish; census puts it with signs).

/// `currentFishItemIndex` before the first `UseFish`.
pub const NO_FISH: i32 = -1;

/// port: FishMount.Save — after StorageContainer's: `simpleInt.value` (made when absent).
pub fn save(current_fish_item_index: i32) -> i32 {
    current_fish_item_index
}
