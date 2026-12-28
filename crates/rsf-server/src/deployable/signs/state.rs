//! Each sign's `rsf_deploy::signs::Sign`: its prefab's slots after `ServerInit`, a restored
//! record's messages (`Load`), live flags and owner. Kept as a [`SignState`] only once edited, or on a placed
//! OrnateFrame (`FrameText` null, which the `syncVars` bytes can't say): a first insert moves the entity to a new
//! archetype, which no untouched sign should.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_deploy::env::Env;
use rsf_deploy::signs::{self, Class, Frame, Lights, Sign};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::generated::unityengine::Color;

use super::access;
use crate::deployable::ctx;
use crate::entity::saved::Restored;

#[derive(Component, Debug, Clone)]
pub struct SignState(pub Sign);

/// The engine side of `rsf_deploy::env::Env`.
pub struct WorldEnv<'w>(pub &'w World);

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        crate::farming::entity_of(self.0, player).is_some_and(|p| access::can_build(self.0, p))
    }
}

pub fn class(world: &World, e: Entity) -> Option<Class> {
    Class::of(ctx::prefab(world, e)?.chain.iter().map(String::as_str))
}

/// The editing player as the checks read it.
pub fn player(world: &World, p: Entity) -> signs::Player {
    let pl = world.get::<crate::entity::player::Player>(p);
    signs::Player {
        id: ctx::net_id(world, p),
        userid: pl.map_or(0, |x| x.userid),
        flags: pl.map_or(0, |x| x.flags),
        owner_id: 0,
        held_item: None,
    }
}

fn color(c: &Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

/// port: Signage.Load
/// port: CarvablePumpkin.Load
/// port: PhotoFrame.Load
/// port: NeonSign.Load
/// — a restored record's messages; its sync vars (`AutoLoadSyncVars`) are [`current`]'s.
#[crate::probe::hit]
fn load(world: &World, s: &mut Sign, msg: &ProtoEntity) {
    if let Some(m) = msg.sign.as_deref() {
        signs::load_sign(&mut WorldEnv(world), s, &m.image_ids, m.imageid, &m.edit_history);
    }
    if let Some(m) = msg.photo_frame.as_deref() {
        s.photo_entity = m.photo_entity_id.0;
        s.overlay_crc = m.overlay_image_crc;
        s.edit_history = m.edit_history.clone();
    }
    if let (Some(n), Some(m)) = (s.neon.as_mut(), msg.neon_sign.as_deref()) {
        let l = m.frame_lighting.iter();
        n.frame_lighting = Some(l.map(|l| Lights {
            top_left: color(&l.top_left),
            top_right: color(&l.top_right),
            bottom_left: color(&l.bottom_left),
            bottom_right: color(&l.bottom_right),
        }).collect());
        n.current_frame = m.current_frame.mono_clamp(0, s.texture_count as i32);
        n.animation_speed = m.animation_speed.mono_clamp(0.5, 5.0);
    }
}

/// `e`'s sign now, `None` when it is none of the family's classes.
pub fn current(world: &World, e: Entity) -> Option<Sign> {
    let kept = world.get::<SignState>(e);
    let no_text = kept.is_some_and(|s| s.0.frame_text.is_none());
    let mut s = match kept {
        Some(s) => s.0.clone(),
        None => {
            let class = class(world, e)?;
            let info = ctx::prefab(world, e)?;
            let count = info.fields.base.paintable_sources.unwrap_or(0);
            let mut s = Sign::new(ctx::net_id(world, e), class, count, info.is("NeonSign"));
            s.frame = Frame::of(info.chain.iter().map(String::as_str));
            s.has_toggle = info.chain.first().is_some_and(|t| Sign::has_toggle_type(t));
            signs::server_init(&mut WorldEnv(world), &mut s);
            if let Some(r) = world.get::<Restored>(e) {
                load(world, &mut s, &r.0);
            }
            s
        }
    };
    s.flags = ctx::flags(world, e);
    s.owner_id = access::owner(world, e);
    let shop = crate::children::parent_of(world, e).filter(|&p| ctx::is(world, p, crate::deployable::rentable::CLASS));
    s.rentable_shop_owner = shop.map(|p| crate::deployable::rentable::vars::owner(world, p));
    let vars = world.get::<Restored>(e).and_then(|r| r.0.base_entity.as_deref()?.sync_vars.as_deref());
    super::sync::read_vars(&mut WorldEnv(world), &mut s, vars);
    // the bytes write null as ""
    if no_text && s.frame_text.as_deref() == Some("") {
        s.frame_text = None;
    }
    Some(s)
}

/// Runs `f` on `e`'s sign and keeps the result; false when `e` is no sign.
pub fn edit(world: &mut World, e: Entity, f: impl FnOnce(&mut dyn Env, &mut Sign)) -> bool {
    let Some(mut s) = current(world, e) else { return false };
    f(&mut WorldEnv(world), &mut s);
    world.entity_mut(e).insert(SignState(s));
    true
}
