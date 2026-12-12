//! `[Sync]` properties of the graph's classes: a setter stores a changed value and names the weaver
//! id the host queues (`QueueSyncVar`); the host owns the send and the save
//! (`io/liquid.rs`, `io/fuse.rs`, `io/tank.rs`).

/// `IsSyncVarEqual` (EqualityComparer.Default) then the store: the weaver id to queue on a change.
fn set<T: PartialEq>(field: &mut T, value: T, weaver: u8) -> Option<u8> {
    if *field == value {
        return None;
    }
    *field = value;
    Some(weaver)
}

/// port: WaterTreatmentWaterTank.__GetWeaverID
pub fn tank_weaver_id(name: &str) -> u8 {
    crate::trace::mark("WaterTreatmentWaterTank.__GetWeaverID");
    if name == "Pressure" { 0 } else { u8::MAX }
}

/// port: ItemBasedFlowRestrictor.__GetWeaverID
pub fn restrictor_weaver_id(name: &str) -> u8 {
    if name == "PassthroughItemId" { 0 } else { u8::MAX }
}

/// port: LiquidContainer.__GetWeaverID
pub fn liquid_weaver_id(name: &str) -> u8 {
    if name == "WaterLevel" { 0 } else { u8::MAX }
}

/// port: ItemBasedFlowRestrictor.set_PassthroughItemId
pub fn set_passthrough_item_id(field: &mut i32, value: i32) -> Option<u8> {
    crate::trace::mark("ItemBasedFlowRestrictor.set_PassthroughItemId");
    set(field, value, restrictor_weaver_id("PassthroughItemId"))
}

/// port: LiquidContainer.set_WaterLevel
pub fn set_water_level(field: &mut u8, value: u8) -> Option<u8> {
    crate::trace::mark("LiquidContainer.set_WaterLevel");
    set(field, value, liquid_weaver_id("WaterLevel"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setters_queue_only_changes() {
        let mut v = 0;
        assert_eq!(set_passthrough_item_id(&mut v, 0), None);
        assert_eq!(set_passthrough_item_id(&mut v, 1545779598), Some(0));
        assert_eq!(v, 1545779598);
        let mut w = 3u8;
        assert_eq!(set_water_level(&mut w, 3), None);
        assert_eq!(set_water_level(&mut w, 7), Some(0));
        assert_eq!(tank_weaver_id("Other"), 255);
    }
}
