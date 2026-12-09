//! `BaseEntity.FlagsUpdateScope` ([`H::Scope`]): the hand port's scope, held by the cx from
//! `StartSetFlags` to its `Dispose`.

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::entity::flags_port::{self, FlagsUpdateMode, FlagsUpdateScope};

/// Vanilla's `FlagsUpdateMode` values (BaseEntity.cs:170).
fn mode(m: i32) -> FlagsUpdateMode {
    match m {
        0 => FlagsUpdateMode::Local,
        1 => FlagsUpdateMode::SendNetworkUpdateFlags,
        2 => FlagsUpdateMode::SendNetworkUpdate,
        3 => FlagsUpdateMode::SendNetworkUpdateImmediate,
        _ => unbound(&format!("FlagsUpdateMode {m}")),
    }
}

impl EcsCx<'_> {
    pub(super) fn start_set_flags(&mut self, this: H, m: i32) -> H {
        let scope = flags_port::start_set_flags(&self.world, self.e(this), mode(m));
        self.scopes.push(scope);
        H::Scope(self.scopes.len() as u32 - 1)
    }

    fn scope(&self, h: H) -> FlagsUpdateScope {
        match h {
            H::Scope(i) => self.scopes[i as usize],
            _ => unbound(&format!("FlagsUpdateScope {h:?}")),
        }
    }
}

impl T_BaseEntity_FlagsUpdateScope for EcsCx<'_> {
    fn BaseEntity_FlagsUpdateScope__Set(&mut self, this: H, f: i32, b: bool, recursive: bool) {
        self.scope(this).set(&mut self.world, f, b, recursive);
    }

    fn BaseEntity_FlagsUpdateScope__System_IDisposable_Dispose(&mut self, this: H) {
        self.scope(this).dispose(&mut self.world);
    }
}
