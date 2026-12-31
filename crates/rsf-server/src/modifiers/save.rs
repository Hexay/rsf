//! `PlayerModifiers.Save` / `Load` (the player proto's `modifiers`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Modifier as ProtoModifier, PlayerModifiers as ProtoModifiers};

use super::{Modifier, PlayerModifiers, Source, Type, digestion_compatible, get_mut};

/// port: PlayerModifiers.Save — disk drops interactions; the network form shows the yields at
/// the digestion boost (value ×, times ÷ the time rate).
#[crate::probe::hit]
pub fn save_of(m: &PlayerModifiers, for_disk: bool) -> ProtoModifiers {
    let boost = m.get_value(Type::DIGESTION_BOOST, 1.0);
    let time = m.get_value(Type::DIGESTION_BOOST_TIME_MOD, 1.0);
    let modifiers = m
        .all
        .iter()
        .filter(|x| !for_disk || x.source != Source::INTERACTION)
        .map(|x| {
            let mut p = ProtoModifier {
                r#type: x.kind,
                source: x.source,
                value: x.value,
                time_remaining: x.time_remaining,
                duration: x.duration,
            };
            if !for_disk && digestion_compatible(x.kind) {
                p.duration /= time;
                p.time_remaining /= f64::from(time);
                p.value *= boost;
            }
            p
        })
        .collect();
    ProtoModifiers { modifiers }
}

/// The player's `modifiers` for its snapshot or save (empty for a player without any yet).
pub fn save(world: &World, player: Entity, for_disk: bool) -> ProtoModifiers {
    world.get::<PlayerModifiers>(player).map_or_else(ProtoModifiers::default, |m| save_of(m, for_disk))
}

/// port: PlayerModifiers.Load — `RemoveAll`, then each one re-added (disk: no interactions).
#[crate::probe::hit]
pub fn load(world: &mut World, player: Entity, proto: &ProtoModifiers, from_disk: bool) {
    let god = crate::entity::player::is_god(world, player);
    get_mut(world, player).load(&proto.modifiers, from_disk, god);
}

impl PlayerModifiers {
    pub fn load(&mut self, saved: &[ProtoModifier], from_disk: bool, god: bool) {
        self.remove_all();
        for p in saved.iter().filter(|p| !from_disk || p.source != Source::INTERACTION) {
            let x = Modifier {
                kind: p.r#type,
                source: p.source,
                value: p.value,
                duration: p.duration,
                time_remaining: p.time_remaining,
            };
            self.add(x, god);
        }
    }
}
