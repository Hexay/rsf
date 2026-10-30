//! `TelephoneManager` (numbers, lookup, active calls, the directory) and the phones' `Save` part.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PhoneDirectory, PhoneDirectoryDirectoryEntry};

use super::phone::{IDLE, Phone};
use crate::deployable::ctx;
use crate::entity::save::SaveInfo;

const MIN_NUMBER: i32 = 10_000_000;
const MAX_NUMBER: i32 = 99_990_000;

/// `TelephoneManager.allTelephones` in insertion order.
#[derive(Resource, Debug, Default)]
pub struct Telephones(pub Vec<(i32, Entity)>);

/// port: TelephoneManager.GetUnusedTelephoneNumber
pub fn unused_number(world: &mut World) -> i32 {
    const SITE: &str = "TelephoneManager.GetUnusedTelephoneNumber";
    let mut n = crate::rand::range_int(world, SITE, MIN_NUMBER, MAX_NUMBER);
    let mut tries = 0;
    while tries < 1000 && world.get_resource_or_init::<Telephones>().0.iter().any(|(k, _)| *k == n) {
        tries += 1;
        n = crate::rand::range_int(world, SITE, MIN_NUMBER, MAX_NUMBER);
    }
    if tries == 1000 {
        n = world.resource::<Telephones>().0.iter().map(|(k, _)| *k).max().unwrap_or(MAX_NUMBER).max(MAX_NUMBER) + 1;
    }
    n
}

/// port: TelephoneManager.RegisterTelephone
pub fn register(world: &mut World, e: Entity, number: i32) {
    let list = &mut world.get_resource_or_init::<Telephones>().0;
    if number != 0 && !list.iter().any(|(k, _)| *k == number) {
        list.push((number, e));
    }
}

/// port: PhoneController.DoServerDestroy → TelephoneManager.DeregisterTelephone — whatever is
/// registered under the phone's number goes.
pub fn deregister(world: &mut World, e: Entity) {
    let Some(number) = world.get::<Phone>(e).map(|p| p.number) else { return };
    if let Some(mut list) = world.get_resource_mut::<Telephones>() {
        list.0.retain(|&(k, _)| k != number);
    }
}

/// port: TelephoneManager.GetTelephone — a phone gone some other way than a kill is dropped here.
pub fn telephone(world: &mut World, number: i32) -> Option<Entity> {
    let found = world.get_resource_or_init::<Telephones>().0.iter().find(|(k, _)| *k == number).map(|&(_, e)| e)?;
    if world.get::<Phone>(found).is_some() {
        return Some(found);
    }
    world.resource_mut::<Telephones>().0.retain(|(k, _)| *k != number);
    None
}

/// port: TelephoneManager.GetCurrentActiveCalls
pub fn active_calls(world: &mut World) -> usize {
    let list = world.get_resource_or_init::<Telephones>().0.clone();
    list.iter().filter(|(_, e)| world.get::<Phone>(*e).is_some_and(|p| p.state != IDLE)).count() / 2
}

/// port: TelephoneManager.GetPhoneDirectory — vanilla's `count >= startIndex` kept.
pub fn directory(world: &mut World, ignore: i32, page: i32, per_page: usize) -> PhoneDirectory {
    let list = world.get_resource_or_init::<Telephones>().0.clone();
    let start = page * per_page as i32;
    let mut count = 0;
    let mut dir = PhoneDirectory::default();
    let mut add = |player_only: bool, dir: &mut PhoneDirectory| {
        for &(k, pe) in &list {
            let Some(p) = world.get::<Phone>(pe) else { continue };
            if k == ignore || p.name.is_empty() || p.can_modify_name != player_only {
                continue;
            }
            count += 1;
            if count >= start {
                dir.entries.push(PhoneDirectoryDirectoryEntry { phone_number: p.number, phone_name: Some(p.name.clone()) });
                if dir.entries.len() >= per_page {
                    dir.at_end = false;
                    return true;
                }
            }
        }
        false
    };
    if !add(true, &mut dir) && !add(false, &mut dir) {
        dir.at_end = true;
    }
    dir
}

/// port: Telephone.Save / MobilePhone.Save (the `telephone` part; voicemail is never stored).
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(p) = world.get::<Phone>(e) else { return };
    let mut t = msg.telephone.as_deref().cloned().unwrap_or_default();
    t.phone_number = p.number;
    t.phone_name = Some(p.name.clone());
    t.last_number = p.last_dialed;
    t.saved_numbers = p.saved_numbers.as_ref().map(|s| {
        Box::new(PhoneDirectory {
            entries: s
                .iter()
                .map(|(n, name)| PhoneDirectoryDirectoryEntry { phone_number: *n, phone_name: Some(name.clone()) })
                .collect(),
            at_end: false,
        })
    });
    if !info.for_disk {
        t.using_player.0 = p.current_player.map_or(0, |u| ctx::net_id(world, u));
    }
    msg.telephone = Some(Box::new(t));
}
