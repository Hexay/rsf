//! The locks' parts of `Save`: CodeLock's `codeLock`, KeyLock's `keyLock` and owner info.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{CodeLock as ProtoCodeLock, CodeLockPrivate, Entity as ProtoEntity, KeyLock as ProtoKeyLock, OwnerInfo};

use super::lock::{Kind, LockState};
use crate::entity::save::SaveInfo;

/// port: CodeLock.Save — `hasCode`, `hasGuestCode`, the viewer's `hasAuth`/`hasGuestAuth`; on
/// disk the codes and lists (`pv`) instead of the viewer's.
#[crate::probe::hit]
pub fn code_lock(world: &World, l: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(Kind::Code(c)) = world.get::<LockState>(l).map(|s| &s.kind) else { return };
    let uid = if info.for_disk { None } else { Some(super::viewer_userid(world, info.for_connection)) };
    msg.code_lock = Some(Box::new(ProtoCodeLock {
        has_code: !c.code.is_empty(),
        has_guest_code: !c.guest_code.is_empty(),
        has_auth: uid.is_some_and(|u| c.whitelist.contains(&u)),
        has_guest_auth: uid.is_some_and(|u| c.guests.contains(&u)),
        pv: info.for_disk.then(|| {
            Box::new(CodeLockPrivate {
                code: Some(c.code.clone()),
                users: c.whitelist.clone(),
                guest_code: Some(c.guest_code.clone()),
                guest_users: c.guests.clone(),
            })
        }),
    }));
}

/// port: KeyLock.Save — `keyLock.code` on disk (its `ownerInfo` there: `persist::disk`).
/// port: BaseEntity.Save's `ownerInfo` (`KeyLock.ShouldNetworkOwnerInfo`): the viewer's own id
/// when it is the owner, else 0.
#[crate::probe::hit]
pub fn key_lock(world: &World, l: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<LockState>(l) else { return };
    let Kind::Key(k) = &s.kind else { return };
    if info.for_disk {
        msg.key_lock = Some(Box::new(ProtoKeyLock { code: k.key_code }));
        return;
    }
    let uid = super::viewer_userid(world, info.for_connection);
    msg.owner_info = Some(Box::new(OwnerInfo { steamid: if s.owner == uid { uid } else { 0 } }));
}
