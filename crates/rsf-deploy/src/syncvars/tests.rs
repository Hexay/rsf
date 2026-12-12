use super::*;

#[test]
fn balloon_round_trips_autosave() {
    let mut v = Vars::new(&PARTY_BALLOON);
    assert_eq!(set(&mut v, "BalloonText", Val::Str(Some("hi".into()))), Some(0));
    assert_eq!(set(&mut v, "TextColour", Val::Color([1.0; 4])), Some(2));
    assert_eq!(set(&mut v, "TextColour", Val::Color([1.0; 4])), None);
    let mut buf = Vec::new();
    let (_, saved) = auto_save_sync_vars(&v, &mut buf);
    let Some(saved) = saved else { panic!("no syncVars") };
    assert_eq!(saved.len(), 4 + 2 + 16 + 16);
    let mut w = Vars::new(&PARTY_BALLOON);
    assert!(auto_load_sync_vars(&mut w, Some(&saved)));
    assert_eq!(w, v);
}

#[test]
fn boombox_resets_to_full_volume_and_nan_is_equal() {
    let mut v = Vars::new(&DEPLOYABLE_BOOM_BOX);
    assert_eq!(set(&mut v, "Volume", Val::F32(f32::NAN)), Some(0));
    assert_eq!(set(&mut v, "Volume", Val::F32(f32::NAN)), None);
    reset_sync_vars(&mut v);
    assert_eq!(get(&v, "Volume"), Some(&Val::F32(1.0)));
}

#[test]
fn wheel_switch_skips_autosave_and_owns_ids_0_to_2() {
    let v = Vars::new(&ITEM_RESTRICTED_WHEEL_SWITCH);
    assert_eq!(auto_save_sync_vars(&v, &mut Vec::new()), (true, None));
    assert!(should_invalidate_cache(&ITEM_RESTRICTED_WHEEL_SWITCH, 2));
    assert!(!should_invalidate_cache(&ITEM_RESTRICTED_WHEEL_SWITCH, 3));
    assert_eq!(weaver_id(&ITEM_RESTRICTED_WHEEL_SWITCH, "outputtedPower"), 2);
    assert_eq!(weaver_id(&CHANDELIER, "Other"), 255);
}

#[test]
fn short_read_keeps_value() {
    let mut v = Vars::new(&MANNEQUIN);
    set(&mut v, "PoseIndex", Val::I32(3));
    let mut r: &[u8] = &[1, 2];
    assert_eq!(on_sync_var(&mut v, 0, &mut r, false), (true, Some(ReadPastEnd)));
    assert_eq!(get(&v, "PoseIndex"), Some(&Val::I32(3)));
    assert_eq!(on_sync_var(&mut v, 1, &mut r, false), (false, None));
}
