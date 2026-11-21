//! `NPCPlayer.TryUseThrownWeapon` (both overloads: `item.uid` set = the Item one) and
//! `NPCPlayer.AttemptReload` vectors. `IsVisible` is unprobed: answered by whether the record's
//! next call is `UseThrownWeapon`, as `Oracle::next_is` answers other unreadable gates.

use std::collections::HashSet;

use rsf_ai::math::V3;
use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_val;
use rsf_vectors::Vector;
use serde_json::{Map, Value};

use super::catch;
use super::host_impl::unrecorded;
use super::oracle::Oracle;
use super::value::{f, v3};
use crate::reload::{attempt_reload, HeldReload, ReloadHost};
use crate::thrown::{ThrowHost, Thrower};

const USE: &str = "NPCPlayer.UseThrownWeapon";
const NEXT_BEAN: &str = "ScarecrowNPC.NextBeanCanAllowedTime";
const BEAN_DELAY: &str = "ConVar.Halloween.scarecrow_throw_beancan_global_delay";

struct Throw<'o, 'v> {
    o: &'o mut Oracle<'v>,
    next_bean: Option<f32>,
}

impl ThrowHost for Throw<'_, '_> {
    fn time(&self) -> f32 {
        crate::host::Host::time(self.o)
    }
    fn position(&mut self) -> V3 {
        self.o.this_v("transform.position").and_then(v3).unwrap_or_else(|| unrecorded("transform.position"))
    }
    fn center_point(&mut self) -> V3 {
        V3::default()
    }
    fn target_position(&mut self, t: u64) -> V3 {
        self.o.position_of(t).unwrap_or_else(|| unrecorded("target transform.position"))
    }
    fn find_thrown_weapon(&mut self) -> Option<u64> {
        self.o.this_v("FindThrownWeapon().uid").and_then(Value::as_u64)
    }
    fn is_visible(&mut self, _from: V3, _to: V3) -> bool {
        self.o.next_is(USE)
    }
    fn use_thrown_weapon(&mut self, _item: u64, target: u64) -> bool {
        let owner = self.o.owner;
        self.o.leaf(USE, Some(owner), &[("target", Value::from(target))]).as_bool().unwrap_or(false)
    }
    fn is_scarecrow(&self) -> bool {
        self.o.scarecrow
    }
    fn delay_next_bean_can(&mut self, now: f32) {
        let d = self.o.v.pre.s.get(BEAN_DELAY).map_or_else(|| unrecorded(BEAN_DELAY), f);
        self.next_bean = Some((f64::from(now) + f64::from(d)) as f32);
    }
}

/// port: NPCPlayer.TryUseThrownWeapon(BaseEntity,float)
/// port: NPCPlayer.TryUseThrownWeapon(Item,BaseEntity,float)
pub fn run_throw(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let owner = v.ent.ok_or("no this id")?;
    let mut o = Oracle::new(v, probed, owner);
    if o.this_v("lastThrowTime").is_none() || v.pre.time().is_none() {
        return Err("no throw state (pre-npc8 capture)".into());
    }
    let target = v.args.get("target").and_then(Value::as_u64).ok_or("no target")?;
    let rate = v.args.get("attackRate").map_or(0.0, f);
    let item = v.args.get("item.uid").and_then(Value::as_u64);
    let mut t = Thrower { last_throw_time: o.this_f("lastThrowTime") };
    o.trace.enter(&v.f, Some(owner), &[]);
    let (ret, next_bean) = catch(|| {
        let mut h = Throw { o: &mut o, next_bean: None };
        let r = match item {
            Some(i) => t.try_use_item(&mut h, i, target, rate),
            None => try_use_entity(&mut t, &mut h, target, rate),
        };
        (r, h.next_bean)
    })?;
    o.trace.exit(None);
    let mut m = Map::new();
    m.insert("lastThrowTime".into(), f32_val(t.last_throw_time));
    let mut obs = Observed { rng: Some(o.rng_state()), ret: Some(Value::Bool(ret)), ..Default::default() };
    obs.nodes.insert(owner, m);
    // The entity overload's static write is its nested Item call's.
    if let Some(b) = next_bean.map(f32_val).or_else(|| v.pre.s.get(NEXT_BEAN).cloned()).filter(|_| item.is_some()) {
        obs.statics.insert(NEXT_BEAN.into(), b);
    }
    obs.calls = std::mem::take(&mut o.trace.calls);
    Ok(obs)
}

/// The entity overload's body with its probed Item-overload call answered from the record.
fn try_use_entity(t: &mut Thrower, h: &mut Throw, target: u64, rate: f32) -> bool {
    if t.has_cooldown(h.time()) {
        return false;
    }
    let Some(_) = h.find_thrown_weapon() else {
        t.last_throw_time = h.time();
        return false;
    };
    let owner = h.o.owner;
    let args = [("target", Value::from(target)), ("attackRate", Oracle::f_arg(rate))];
    let r = h.o.leaf("NPCPlayer.TryUseThrownWeapon", Some(owner), &args).as_bool().unwrap_or(false);
    if r {
        t.last_throw_time = h.time();
    }
    r
}

struct Reload<'o, 'v> {
    o: &'o mut Oracle<'v>,
}

impl ReloadHost for Reload<'_, '_> {
    fn attack_entity(&mut self) -> Option<HeldReload> {
        self.o.this_v("GetAttackEntity()")?;
        let i = |k: &str| self.o.this_v(&format!("GetAttackEntity().{k}")).and_then(Value::as_i64).map(|x| x as i32);
        Some(match (i("primaryMagazine.contents"), i("primaryMagazine.capacity"), i("ammo"), i("maxAmmo")) {
            (Some(contents), Some(capacity), ..) => HeldReload::Projectile { contents, capacity },
            (_, _, Some(ammo), Some(max_ammo)) => HeldReload::FlameThrower { ammo, max_ammo },
            _ => HeldReload::Other,
        })
    }
    fn server_reload(&mut self) {
        let held = self.o.this_v("GetAttackEntity()").and_then(Value::as_u64);
        let name = if self.o.this_v("GetAttackEntity().ammo").is_some() { "FlameThrower.ServerReload" } else { "BaseProjectile.ServerReload" };
        self.o.leaf(name, held, &[]);
    }
}

/// port: NPCPlayer.AttemptReload
pub fn run_reload(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let owner = v.ent.ok_or("no this id")?;
    let mut o = Oracle::new(v, probed, owner);
    if o.this_v("GetAttackEntity()").is_none() {
        return Err("no held-weapon state (pre-npc8 capture)".into());
    }
    o.trace.enter(&v.f, Some(owner), &[]);
    catch(|| attempt_reload(&mut Reload { o: &mut o }))?;
    o.trace.exit(None);
    Ok(Observed { rng: Some(o.rng_state()), calls: std::mem::take(&mut o.trace.calls), ..Default::default() })
}
