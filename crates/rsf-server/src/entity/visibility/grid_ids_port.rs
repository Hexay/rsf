//! `NetworkVisibilityGrid` static id encoding (NetworkVisibilityGrid.cs:167-177, 845-857).
//! Breadth pass: unwired.

use super::ROOM_GROUP_START;

/// `MaxRoomGroups`.
pub const MAX_ROOM_GROUPS: i32 = 6_553_600;

/// port: NetworkVisibilityGrid.EncodeCoord
#[crate::probe::hit]
pub fn encode_coord(x: i32, y: i32, layer: i32) -> u32 {
    (((layer & 0xF) << 28) | ((x & 0x3FFF) << 14) | (y & 0x3FFF)) as u32
}

/// port: NetworkVisibilityGrid.IsRoomGroupId
#[crate::probe::hit]
pub fn is_room_group_id(group_id: u32) -> bool {
    group_id >= ROOM_GROUP_START
}

/// port: NetworkVisibilityGrid.RoomGroupId
#[crate::probe::hit]
pub fn room_group_id(index: i32) -> u32 {
    (-MAX_ROOM_GROUPS).wrapping_add(index) as u32
}

/// port: NetworkVisibilityGrid.RoomGroupIndex
#[crate::probe::hit]
pub fn room_group_index(id: u32) -> i32 {
    (id as i32).wrapping_sub(-MAX_ROOM_GROUPS)
}

/// port: NetworkVisibilityGrid.GetOrCreateFromHardcoded
#[crate::probe::hit]
pub fn get_or_create_from_hardcoded(hardcoded: &mut [bool], id: u32) -> u32 {
    // gotcha: vanilla's `groupLayer[groupId]` throws past `startID`; ours ignores it.
    if let Some(slot) = hardcoded.get_mut(id as usize) {
        *slot = true;
    }
    id
}
