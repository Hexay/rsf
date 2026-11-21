//! Gen2 animals' weaver sync vars, save fields and shearing amounts, cases from the decompile.

use rsf_ai::animal::critter_sync::CritterSync;
use rsf_ai::animal::syncvars::{SyncBase, SyncRead, autosave_buffer};
use rsf_ai::livestock::persist::Saved;
use rsf_ai::livestock::produce::Fleece;
use rsf_ai::livestock::shear::ItemAmount;
use rsf_ai::livestock::specials::Specials;
use rsf_ai::livestock::syncvars::LivestockSyncEnv;
use rsf_ai::livestock::{Convars, Livestock, LivestockEnv, Need};
use rsf_ai::math::V3;

#[derive(Default)]
struct Env {
    logs: Vec<String>,
    developer: i32,
    base_writes: Vec<u8>,
}

impl SyncBase for Env {
    fn developer(&self) -> i32 {
        self.developer
    }
    fn debug_log(&mut self, m: &str) {
        self.logs.push(m.into());
    }
    fn net_id(&self) -> u64 {
        42
    }
    fn base_write_sync_var(&mut self, id: u8, _out: &mut Vec<u8>) -> bool {
        self.base_writes.push(id);
        false
    }
    fn base_on_sync_var(&mut self, _id: u8, _r: &mut dyn SyncRead, _f: bool) -> bool {
        false
    }
    fn base_write_autosave(&mut self, _out: &mut Vec<u8>) {}
    fn base_read_autosave(&mut self, _r: &mut dyn SyncRead) {}
    fn base_reset_sync_vars(&mut self) {}
    fn base_should_invalidate_cache(&self, _id: u8) -> bool {
        false
    }
    fn log_exception(&mut self, var: &str) {
        self.logs.push(format!("exception {var}"));
    }
}

impl LivestockEnv for Env {
    fn time(&self) -> f32 {
        0.0
    }
    fn has_flag(&self, _f: u32) -> bool {
        false
    }
    fn set_flag_networked(&mut self, _f: u32, _v: bool) {}
    fn is_night(&self) -> bool {
        false
    }
    fn entity_exists(&mut self, _id: u64) -> bool {
        false
    }
    fn entity_position(&mut self, _id: u64) -> Option<V3> {
        None
    }
    fn is_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn is_dead(&mut self, _id: u64) -> bool {
        false
    }
    fn own_is_dead(&mut self) -> bool {
        false
    }
    fn own_position(&mut self) -> V3 {
        [0.0; 3]
    }
    fn player_dead_sleeping_or_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn own_id(&self) -> u64 {
        1
    }
}

impl LivestockSyncEnv for Env {
    fn is_server(&self) -> bool {
        true
    }
}

/// A `NetRead` over bytes in the write encodings.
struct Reader(Vec<u8>, usize);

impl Reader {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let b = self.0.get(self.1..self.1 + N)?.try_into().ok()?;
        self.1 += N;
        Some(b)
    }
}

impl SyncRead for Reader {
    fn bool(&mut self) -> Option<bool> {
        self.take::<1>().map(|b| b[0] != 0)
    }
    fn int32(&mut self) -> Option<i32> {
        self.take::<4>().map(i32::from_le_bytes)
    }
    fn string(&mut self) -> Option<String> {
        let n = u32::from_le_bytes(self.take::<4>()?) as usize;
        let s = String::from_utf8(self.0.get(self.1..self.1 + n)?.to_vec()).ok()?;
        self.1 += n;
        Some(s)
    }
    fn entity_id(&mut self) -> Option<u64> {
        self.take::<8>().map(u64::from_le_bytes)
    }
    fn vector3(&mut self) -> Option<V3> {
        let mut v = [0.0; 3];
        for c in &mut v {
            *c = f32::from_le_bytes(self.take::<4>()?);
        }
        Some(v)
    }
}

#[test]
fn livestock_autosave_round_trip() {
    let mut e = Env { developer: 3, ..Default::default() };
    let a = Livestock { is_male: true, animal_name: Some("Bess".into()), home_tc: Some(9), genes: -5, ..Default::default() };
    let mut buf = Vec::new();
    let bytes = a.auto_save(&mut e, &mut buf);
    // bool + 3 refs + "Bess" + 2 ints
    assert_eq!(bytes.len(), 1 + 8 + (4 + 4) + 8 + 8 + 4 + 4);
    assert_eq!(e.logs[0], "SyncVar Writing: IsMale for 42");
    let mut b = Livestock::default();
    let mut sp = Specials::default();
    assert!(b.auto_load(&mut e, &mut sp, Some(&mut Reader(bytes, 0))));
    assert!(b.is_male && b.home_tc == Some(9) && b.genes == -5 && b.pregnant_partner.is_none());
    assert_eq!(b.animal_name.as_deref(), Some("Bess"));
}

#[test]
fn failed_read_keeps_value_and_logs() {
    let mut e = Env::default();
    let mut c = CritterSync { animal_name: Some("Old".into()) };
    assert!(c.on_sync_var(&mut e, 0, &mut Reader(vec![9, 0], 0), false), "id 0 is handled even when the read throws");
    assert_eq!(c.animal_name.as_deref(), Some("Old"));
    assert_eq!(e.logs, ["exception AnimalName"]);
    assert!(!c.write_sync_var(&mut e, 3, &mut Vec::new()) && e.base_writes == [3], "other ids go to the base");
}

#[test]
fn autosave_buffer_keeps_stale_tail() {
    let mut buf = Vec::new();
    assert_eq!(autosave_buffer(&[1, 2, 3], &mut buf), [1, 2, 3]);
    assert_eq!(autosave_buffer(&[7], &mut buf), [7, 2, 3], "shorter write: _autosaveBuffer isn't replaced");
}

#[test]
fn sheep_fleece_quarters() {
    let cv = Convars { genes_enabled: false, ..Default::default() };
    let a = Livestock::default();
    let wool = ItemAmount { item: Some(1), amount: 10.0 };
    let f = Fleece { shorn_quadrants: 0b0101 };
    assert!(f.has_wool(1) && !f.has_wool(0) && f.shorn_count() == 2);
    assert_eq!(Fleece::fleece_amount(&a, &cv, &wool), 10);
    // QuarterSplit(10, 2) = 5 → 5 left on the corpse
    assert_eq!(f.unshorn_amount(&a, &cv, &wool), 5);
    let three = Fleece { shorn_quadrants: 0b0111 };
    assert_eq!(three.unshorn_amount(&a, &cv, &wool), 10 - 30 / 4);
    assert_eq!(Fleece::fleece_amount(&a, &cv, &ItemAmount { item: Some(1), amount: 2.5 }), 2, "RoundToInt: half to even");
}

#[test]
fn init_shared_and_home_load() {
    let mut a = Livestock::default();
    a.init_shared();
    assert_eq!(a.needs, [0.8, 1.0, 1.0]);
    assert_eq!(a.need(Need::Hydration), 1.0);
    a.home_position = [5.0, 0.0, 5.0];
    let mut e = NoopPersist;
    a.load(&mut e, &Saved { home_position: [0.0, 0.0, 1e-6], needs: Some(vec![(0.3, 12.0)]), mother: 0, ..Default::default() });
    assert_eq!(a.home_position, [5.0, 0.0, 5.0], "Vector3 == zero is approximate: kept");
    assert_eq!((a.needs[0], a.need_ticks[0], a.needs[1]), (0.3, 12.0, 1.0));
    assert_eq!(a.herd.mother, None);
}

struct NoopPersist;

impl LivestockEnv for NoopPersist {
    fn time(&self) -> f32 {
        0.0
    }
    fn has_flag(&self, _f: u32) -> bool {
        false
    }
    fn set_flag_networked(&mut self, _f: u32, _v: bool) {}
    fn is_night(&self) -> bool {
        false
    }
    fn entity_exists(&mut self, _id: u64) -> bool {
        false
    }
    fn entity_position(&mut self, _id: u64) -> Option<V3> {
        None
    }
    fn is_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn is_dead(&mut self, _id: u64) -> bool {
        false
    }
    fn own_is_dead(&mut self) -> bool {
        false
    }
    fn own_position(&mut self) -> V3 {
        [0.0; 3]
    }
    fn player_dead_sleeping_or_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn own_id(&self) -> u64 {
        1
    }
}

impl rsf_ai::livestock::persist::PersistEnv for NoopPersist {
    fn save_timers(&mut self) {}
    fn load_timers(&mut self) {}
    fn save_familiarity(&mut self, _s: &mut Saved) {}
    fn load_familiarity(&mut self, _s: &Saved) {}
    fn release_leader_speed(&mut self) {}
    fn leave_needs_queue(&mut self) {}
    fn base_do_server_destroy(&mut self) {}
}
