//! `SleepingBag.Load`: a saved `sleepingBag` record onto the bag's [`Bag`].

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SleepingBag as ProtoBag};

use super::bag::{Bag, fields};

/// port: SleepingBag.Load — `niceName`, `deployerUserID`, `showOnCompass` and `favourite` from
/// `msg.sleepingBag` when it has one. A restored bag takes its record in `bag::server_init`.
#[crate::probe::hit]
pub fn load(world: &mut World, bag: Entity, disk: &ProtoEntity) {
    if let Some(s) = disk.sleeping_bag.as_deref() {
        apply(world, bag, Some(s));
    }
}

/// `saved`'s fields (none: the prefab's name, no deployer) onto the bag's `Bag`, inserted fresh
/// when it has none.
pub(super) fn apply(world: &mut World, bag: Entity, saved: Option<&ProtoBag>) {
    let Some(f) = fields(world, bag) else {
        return;
    };
    let nice_name = saved.and_then(|s| s.name.clone()).unwrap_or(f.nice_name);
    let (deployer, show, favourite) = saved.map_or((0, false, false), |s| (s.deployer_id, s.show_on_compass, s.favourite));
    if let Some(mut b) = world.get_mut::<Bag>(bag) {
        b.deployer = deployer;
        b.nice_name = nice_name;
        b.show_on_compass = show;
        b.favourite = favourite;
        return;
    }
    world.entity_mut(bag).insert(Bag {
        deployer,
        unlock_time: 0.0,
        nice_name,
        show_on_compass: show,
        favourite,
        player_cooldowns: Vec::new(),
        notify_on_init: false,
    });
}
