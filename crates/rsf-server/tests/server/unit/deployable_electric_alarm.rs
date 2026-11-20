use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SmartAlarm};

use crate::deployable::electric::alarm::{AlarmText, load, save};

#[test]
fn an_unconfigured_alarm_saves_the_default_text() {
    let s = save(None);
    assert_eq!(s.notification_title.as_deref(), Some("Alarm"));
    assert_eq!(s.notification_body.as_deref(), Some("Your base is under attack!"));
    assert!(s.subscriptions.is_empty());
}

#[test]
fn a_loaded_alarm_saves_what_it_loaded() {
    let mut world = World::new();
    let e = world.spawn_empty().id();
    let disk = SmartAlarm { subscriptions: vec![7, 3, 7], notification_title: Some("t".into()), notification_body: None };
    load(&mut world, e, &ProtoEntity { smart_alarm: Some(Box::new(disk)), ..Default::default() });
    let s = save(world.get::<AlarmText>(e));
    assert_eq!(s, SmartAlarm { subscriptions: vec![7, 3], notification_title: Some("t".into()), notification_body: None });
}

#[test]
fn a_record_without_smart_alarm_keeps_the_defaults() {
    let mut world = World::new();
    let e = world.spawn_empty().id();
    load(&mut world, e, &ProtoEntity::default());
    assert!(world.get::<AlarmText>(e).is_none());
}
