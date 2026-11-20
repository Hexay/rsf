//! Spawn, parenting, save and load of growables; the host runs `RunUpdate` on the
//! `InvokeRandomized(RunUpdate, planttick, planttick, planttick × 0.1)` timer (`SetGrowing`).

use crate::growth::{change_state, reset_season};
use crate::model::{Env, Farm};
use crate::planter::fertilize_growables;
use crate::quality::calculate_qualities;
use crate::trace::traced;

/// The saved `ProtoBuf.GrowableEntity` fields.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Saved {
    pub state: i32,
    pub total_age: f32,
    pub stage_age: f32,
    pub yield_fraction: f32,
    pub yield_pool: f32,
    pub fertilized: bool,
    pub genes: i32,
    pub previous_genes: i32,
}

/// port: GrowableGenes.GenerateRandom
#[rsf_port::track]
pub fn generate_random(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableGenes.GenerateRandom", None, || vec![("growable", serde_json::Value::from(id))], |fm, _| {
        let Some(weights) = fm.props(id).genes else { return };
        let mut genes = fm.g(id).genes;
        genes.generate_random(&weights, &mut fm.draws());
        fm.gm(id).genes = genes;
    })
}

/// port: GrowableEntity.ServerInit — 10 health, a fresh season, random genes, first qualities
/// (not while a save loads).
#[rsf_port::track]
pub fn server_init(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    fm.gm(id).set_health(10.0);
    reset_season(fm, env, id);
    generate_random(fm, env, id);
    if !fm.loading_save {
        calculate_qualities(fm, env, id, true, false, false);
    }
}

/// port: GrowableEntity.OnParentChanging — a new planter feeds its fertilizer to its plants.
#[rsf_port::track]
pub fn on_parent_changing(fm: &mut Farm, env: &mut dyn Env, id: u64, new_parent: Option<u64>) {
    let ent = |e: Option<u64>| e.map_or(serde_json::Value::Null, serde_json::Value::from);
    let old = fm.g(id).parent;
    let args = || vec![("oldParent", ent(old)), ("newParent", ent(new_parent))];
    traced(fm, env, "GrowableEntity.OnParentChanging", Some(id), args, |fm, env| {
        let planter = new_parent.filter(|p| fm.planters.contains_key(p));
        fm.gm(id).planter = planter;
        fm.gm(id).parent = new_parent;
        if !fm.loading_save
            && let Some(p) = planter
        {
            fertilize_growables(fm, env, p);
        }
        calculate_qualities(fm, env, id, true, false, false);
    })
}

/// port: GrowableEntity.PostServerLoad
#[rsf_port::track]
pub fn post_server_load(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    calculate_qualities(fm, env, id, true, false, false);
}

/// port: GrowableEntity.Load
/// port: GrowableGenes.Load
/// — `None`: no growable message, random genes.
#[rsf_port::track]
pub fn load(fm: &mut Farm, env: &mut dyn Env, id: u64, saved: Option<Saved>) {
    let Some(s) = saved else {
        generate_random(fm, env, id);
        return;
    };
    let g = fm.gm(id);
    g.age = s.total_age;
    g.stage_age = s.stage_age;
    g.yield_ = s.yield_fraction;
    g.fertilized = s.fertilized;
    g.yield_pool = s.yield_pool;
    g.genes.decode(s.genes);
    g.genes.decode_previous(s.previous_genes);
    change_state(fm, env, id, s.state, false, true);
}

/// port: GrowableEntity.Save
/// port: GrowableGenes.Save
#[rsf_port::track]
pub fn save(fm: &Farm, id: u64) -> Saved {
    let g = fm.g(id);
    Saved {
        state: g.state,
        total_age: g.age,
        stage_age: g.stage_age,
        yield_fraction: g.yield_,
        yield_pool: g.yield_pool,
        fertilized: g.fertilized,
        genes: g.genes.encode(),
        previous_genes: g.genes.encode_previous(),
    }
}
