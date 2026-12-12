//! A Save's `info` ([`H::Save`]): the SaveInfo and its `msg` (a [`H::Msg`] root), held by the cx.
//! A base `Save` call is ours' whole flat `entity::save::save` of `this`, as the hand check compares
//! (`vector::save_arg::chain_msg`), so a Save vector checks the emitted override's own writes.

use rsf_emit::unbound;
use rsf_proto::Message as _;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::entity::save::SaveInfo;
use crate::vector::{Cx, FromProbe};

/// A decoded `SaveInfo` arg: the info and its entry msg (`save_arg`'s `msg`; empty when unrecorded).
pub struct SaveArg(pub SaveInfo, pub ProtoEntity);

impl FromProbe for SaveArg {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let info = SaveInfo::from_probe(cx, name)?;
        Ok(Self(info, ProtoEntity::from_probe(cx, "msg").unwrap_or_default()))
    }
}

impl EcsCx<'_> {
    pub fn hold_save(&mut self, a: SaveArg) -> H {
        let msg = self.own(Box::new(a.1));
        self.save = Some((a.0, msg));
        H::Save
    }

    /// The held SaveInfo's msg as the body left it.
    pub fn saved_msg(&mut self) -> Option<Vec<u8>> {
        let (_, m) = self.save?;
        self.with_msg(m, |e: &mut ProtoEntity| e.to_bytes().ok())
    }

    fn info(&self) -> (SaveInfo, H) {
        self.save.unwrap_or_else(|| unbound("SaveInfo: none held"))
    }

    pub(super) fn base_save(&mut self, this: H) {
        let (info, m) = self.info();
        let e = self.e(this);
        // untraced: the hand check's chain_msg runs after its callees are read, so its layer ports aren't callees
        let msg = {
            let _untraced = crate::probe::muted();
            crate::entity::save::save(&self.world, e, info)
        };
        let msg = msg.unwrap_or_else(|| unbound("base Save: this is not networkable"));
        self.with_msg(m, |e: &mut ProtoEntity| *e = msg);
    }
}

impl T_BaseNetworkable_SaveInfo for EcsCx<'_> {
    T_BaseNetworkable_SaveInfo_generated!();
    fn BaseNetworkable_SaveInfo__msg(&mut self, _: H) -> H {
        self.info().1
    }

    fn BaseNetworkable_SaveInfo__forDisk(&mut self, _: H) -> bool {
        self.info().0.for_disk
    }

    fn BaseNetworkable_SaveInfo__forConnection(&mut self, _: H) -> H {
        match self.info().0.for_connection {
            SaveInfo::NO_CONNECTION => H::Null,
            c => H::Conn(c),
        }
    }

    fn BaseNetworkable_SaveInfo__SendingTo(&mut self, _: H, owner: H) -> bool {
        let H::Conn(c) = owner else { return false };
        self.info().0.for_connection == c
    }
}

// written `impl T_X for f` so `rsre emit --bind`'s scan sees each trait as bound
macro_rules! base_saves {
    ($(impl $t:ident for $f:ident with $g:ident),*) => {$(
        impl $t for EcsCx<'_> {
            $g!();
            fn $f(&mut self, this: H, _: H) {
                self.base_save(this)
            }
        }
    )*};
}
base_saves!(
    impl T_BaseMelee for BaseMelee__Save__nv with T_BaseMelee_generated,
    impl T_BaseMountable for BaseMountable__Save__nv with T_BaseMountable_generated,
    impl T_ContainerIOEntity for ContainerIOEntity__Save__nv with T_ContainerIOEntity_generated,
    impl T_DecayEntity for DecayEntity__Save__nv with T_DecayEntity_generated,
    impl T_HeldEntity for HeldEntity__Save__nv with T_HeldEntity_generated,
    impl T_IOEntity for IOEntity__Save__nv with T_IOEntity_generated,
    impl T_StabilityEntity for StabilityEntity__Save__nv with T_StabilityEntity_generated,
    impl T_StorageContainer for StorageContainer__Save__nv with T_StorageContainer_generated
);
