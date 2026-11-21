//! What `Door.Save` / `ApartmentDoor.Save` write and their `Load`.

use super::Door;

/// `ProtoBuf.Door`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorSave {
    pub can_npc_open: bool,
    pub can_hand_open: bool,
    pub is_security_door: bool,
}

/// `ProtoBuf.ApartmentDoor`: `RoomNumber` (null until a room assigns it), `ApartmentId`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApartmentSave {
    pub room_number: Option<String>,
    pub apartment_id: u64,
}

/// port: Door.Save
/// port: ApartmentDoor.Save — `canHandOpen`/`isSecurityDoor` are the prefab's (only
/// `Load` changes them, from the same values).
pub fn save(d: &Door) -> (DoorSave, Option<ApartmentSave>) {
    let door = DoorSave { can_npc_open: d.can_npc_open, can_hand_open: d.def.can_hand_open, is_security_door: d.def.is_security_door };
    (door, d.apartment.clone())
}

/// port: Door.Load
/// port: ApartmentDoor.Load (the record's messages; `Load` also clears the apartment's
/// break-in flag, which the server never sets).
pub fn load(d: &mut Door, door: Option<DoorSave>, apartment: Option<ApartmentSave>) {
    crate::env::mark("Door.Load");
    if let Some(s) = door {
        d.can_npc_open = s.can_npc_open;
        d.def.can_hand_open = s.can_hand_open;
        d.def.is_security_door = s.is_security_door;
    }
    if d.apartment.is_some()
        && let Some(a) = apartment
    {
        d.apartment = Some(a);
    }
}
