use super::*;
use rsf_client::world::PlayerInfo;

#[test]
fn base_rule_needs_sync_position_and_no_bone() {
    let bear = LerpClass::of("Rust.Ai.Gen2.BaseNPC2", true);
    assert!(bear.lerps(0));
    assert!(!bear.lerps(7));
    assert_eq!(bear.params, LerpParams { delay: 0.1, extrapolation: 1.0 });
    assert!(!LerpClass::of("StorageContainer", false).lerps(0));
    assert!(!LerpClass::NONE.lerps(0));
}

#[test]
fn class_overrides() {
    assert!(!LerpClass::of("TreeEntity", true).lerps(0));
    assert!(!LerpClass::of("BoatBuildingBlock", true).lerps(0));
    assert!(LerpClass::of("FreeableLootContainer", false).lerps(9));
    assert_eq!(LerpClass::of("BaseAnimalNPC", true).params.extrapolation, 0.1);
    assert_eq!(LerpClass::of("SmokeGrenade", true).params.extrapolation, 0.0);
    assert_eq!(LerpClass::of("ModularCar", true).params.delay, 0.05);
    assert_eq!(LerpClass::of("F15", true).params, LerpParams { delay: 1.0, extrapolation: 2.0 });
}

fn player(flags: i32, lifestate: i32) -> CachedEntity {
    CachedEntity {
        player: Some(PlayerInfo {
            flags,
            lifestate,
            ..PlayerInfo::default()
        }),
        ..CachedEntity::default()
    }
}

#[test]
fn player_rule() {
    assert!(player_lerps(&player(0, 0), false));
    assert!(!player_lerps(&player(0, 0), true));
    assert!(!player_lerps(&player(SLEEPING, 0), false));
    assert!(!player_lerps(&player(INCAPACITATED, 0), false));
    assert!(player_lerps(&player(SLEEPING | SERVER_FALL, 0), false));
    assert!(player_lerps(&player(SERVER_FALL, 0), true));
    assert!(!player_lerps(&player(SERVER_FALL, DEAD), false));
    assert!(!player_lerps(&CachedEntity::default(), false));
}
