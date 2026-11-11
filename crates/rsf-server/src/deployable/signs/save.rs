//! The family's `Save` parts: `sign` / `photoFrame` / `neonSign`, the owner info every viewer gets
//! (`ShouldNetworkOwnerInfo`) and the `EaselId` sync var (`AutoSaveSyncVars`).

use bevy_ecs::prelude::*;
use rsf_deploy::signs::{self, Class, Lights};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    Entity as ProtoEntity, NeonSign as ProtoNeon, NeonSignLights, OwnerInfo, PhotoFrame as ProtoPhoto, Sign as ProtoSign,
};
use rsf_proto::generated::unityengine::Color;

use super::state::{self, WorldEnv};
use crate::entity::save::SaveInfo;

fn color(c: [f32; 4]) -> Color {
    Color { r: c[0], g: c[1], b: c[2], a: c[3] }
}

fn lights(l: &Lights) -> NeonSignLights {
    NeonSignLights {
        top_left: color(l.top_left),
        top_right: color(l.top_right),
        bottom_left: color(l.bottom_left),
        bottom_right: color(l.bottom_right),
    }
}

/// port: Signage.Save / CarvablePumpkin.Save / PhotoFrame.Save / NeonSign.Save, with
/// BaseEntity.Save's `ownerInfo` (ShouldNetworkOwnerInfo) and Signage/PhotoFrame.AutoSaveSyncVars.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(s) = state::current(world, e) else { return };
    let mut env = WorldEnv(world);
    if signs::should_network_owner_info(&mut env, &s) {
        let viewer = if info.for_disk { 0 } else { crate::base::viewer_userid(world, info.for_connection) };
        msg.owner_info = Some(Box::new(OwnerInfo { steamid: signs::owner_info(s.owner_id, info.for_disk, viewer) }));
    }
    if let Some(b) = msg.base_entity.as_deref_mut() {
        let mut vars = Vec::new();
        if signs::write_sync_var(&mut env, &s, 0, &mut vars) {
            // a subclass (OrnateFrame, ShutterFrame) appends its own vars after the EaselId
            match b.sync_vars.as_mut().filter(|v| v.len() >= vars.len()) {
                Some(old) => old[..vars.len()].copy_from_slice(&vars),
                None => b.sync_vars = Some(vars),
            }
        }
    }
    if s.class.has_slots() {
        let out = signs::save_sign(&s, info.for_disk);
        msg.sign = Some(Box::new(ProtoSign { imageid: 0, image_ids: out.image_ids, edit_history: out.edit_history.unwrap_or_default() }));
    }
    if s.class == Class::PhotoFrame {
        let (photo, crc, history) = signs::save_photo_frame(&s);
        msg.photo_frame = Some(Box::new(ProtoPhoto {
            photo_entity_id: NetworkableId(photo),
            overlay_image_crc: crc,
            edit_history: history.unwrap_or_default(),
        }));
    }
    if let Some(n) = &s.neon {
        msg.neon_sign = Some(Box::new(ProtoNeon {
            frame_lighting: n.frame_lighting.iter().flatten().map(lights).collect(),
            current_frame: n.current_frame,
            animation_speed: n.animation_speed,
        }));
    }
}
