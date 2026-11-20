//! Vanilla `Type.Method` → the port, called with the vector's recorded arguments.

use serde_json::{Map, Value};

use crate::model::{Env, Farm};
use crate::trace::ToVal;
use crate::{exposure, growth, harvest, lifecycle, planter, quality};

type Args<'a> = &'a Map<String, Value>;
pub type Call = fn(&mut Farm, &mut dyn Env, Option<u64>, Args) -> Result<Option<Value>, String>;

fn this_g(ent: Option<u64>, fm: &Farm) -> Result<u64, String> {
    ent.filter(|e| fm.growables.contains_key(e)).ok_or_else(|| "no `this` growable".to_string())
}

fn this_p(ent: Option<u64>, fm: &Farm) -> Result<u64, String> {
    ent.filter(|e| fm.planters.contains_key(e)).ok_or_else(|| "no `this` planter".to_string())
}

fn boolean(a: Args, k: &str) -> Result<bool, String> {
    a.get(k).and_then(Value::as_bool).ok_or(format!("arg {k}"))
}

fn int(a: Args, k: &str) -> Result<i32, String> {
    a.get(k).and_then(Value::as_i64).map(|x| x as i32).ok_or(format!("arg {k}"))
}

fn real(a: Args, k: &str) -> Result<f32, String> {
    a.get(k).and_then(rsf_vectors::format::f32_of).ok_or(format!("arg {k}"))
}

/// An entity argument: its id, `None` for null.
fn ent(a: Args, k: &str) -> Result<Option<u64>, String> {
    match a.get(k) {
        Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or(format!("arg {k}")),
        None => Err(format!("arg {k}")),
    }
}

fn growable_arg(fm: &Farm, a: Args, k: &str) -> Result<u64, String> {
    ent(a, k)?.filter(|e| fm.growables.contains_key(e)).ok_or(format!("arg {k}: no growable"))
}

macro_rules! table {
    ($($name:literal => |$fm:ident, $env:ident, $t:ident, $a:ident| $body:expr;)*) => {
        pub fn get(f: &str) -> Option<Call> {
            Some(match f {
                $($name => {
                    fn call($fm: &mut Farm, $env: &mut dyn Env, $t: Option<u64>, $a: Args) -> Result<Option<Value>, String> {
                        let _ = (&$a, &$t, &$env);
                        Ok(ToVal::to_val(&$body))
                    }
                    call
                })*
                _ => return None,
            })
        }
    };
}

table! {
    "GrowableEntity.RunUpdate" => |fm, env, t, a| growth::run_update(fm, env, this_g(t, fm)?);
    "GrowableEntity.SunRaycast" => |fm, env, t, a| {
        if a.contains_key("checkPosition") {
            return Err("SunRaycast(Vector3) is the engine raycast".into());
        }
        exposure::sun_raycast(fm, env, this_g(t, fm)?)
    };
    "GrowableEntity.CalculateQualities" => |fm, env, t, a| quality::calculate_qualities(fm, env, this_g(t, fm)?, boolean(a, "firstTime")?, boolean(a, "forceArtificialLightUpdates")?, boolean(a, "forceArtificialTemperatureUpdates")?);
    "GrowableEntity.CalculateLightQuality" => |fm, env, t, a| quality::calculate_light_quality(fm, env, this_g(t, fm)?, boolean(a, "forceArtificalUpdate")?);
    "GrowableEntity.CalculateWaterQuality" => |fm, env, t, a| quality::calculate_water_quality(fm, env, this_g(t, fm)?);
    "GrowableEntity.CalculateWaterConsumption" => |fm, env, t, a| quality::calculate_water_consumption(fm, env, this_g(t, fm)?);
    "GrowableEntity.CalculateGroundQuality" => |fm, env, t, a| quality::calculate_ground_quality(fm, env, this_g(t, fm)?, boolean(a, "firstCheck")?);
    "GrowableEntity.CalculateTemperatureQuality" => |fm, env, t, a| quality::calculate_temperature_quality(fm, env, this_g(t, fm)?);
    "GrowableEntity.CalculateOverallQuality" => |fm, env, t, a| quality::calculate_overall_quality(fm, env, this_g(t, fm)?);
    "GrowableEntity.UpdateAge" => |fm, env, t, a| growth::update_age(fm, env, this_g(t, fm)?, real(a, "overallQuality")?);
    "GrowableEntity.UpdateHealthAndYield" => |fm, env, t, a| growth::update_health_and_yield(fm, env, this_g(t, fm)?, real(a, "overallQuality")?, real(a, "actualStageAgeIncrease")?);
    "GrowableEntity.UpdateState" => |fm, env, t, a| growth::update_state(fm, env, this_g(t, fm)?);
    "GrowableEntity.ConsumeWater" => |fm, env, t, a| growth::consume_water(fm, env, this_g(t, fm)?);
    "GrowableEntity.ChangeState" => |fm, env, t, a| growth::change_state(fm, env, this_g(t, fm)?, int(a, "state")?, boolean(a, "resetAge")?, boolean(a, "loading")?);
    "GrowableEntity.Fertilize" => |fm, env, t, a| growth::fertilize(fm, env, this_g(t, fm)?);
    "GrowableEntity.ResetSeason" => |fm, env, t, a| growth::reset_season(fm, env, this_g(t, fm)?);
    "GrowableEntity.PickFruit" => |fm, env, t, a| harvest::pick_fruit(fm, env, this_g(t, fm)?, ent(a, "player")?, boolean(a, "eat")?);
    "GrowableEntity.RemoveDying" => |fm, env, t, a| harvest::remove_dying(fm, env, this_g(t, fm)?, ent(a, "receiver")?);
    "GrowableEntity.OnParentChanging" => |fm, env, t, a| lifecycle::on_parent_changing(fm, env, this_g(t, fm)?, ent(a, "newParent")?);
    "GrowableEntity+GrowableEntityUpdateQueue.RunJob" => |fm, env, t, a| planter::run_job(fm, env, growable_arg(fm, a, "entity")?);
    "GrowableGenes.GenerateRandom" => |fm, env, t, a| lifecycle::generate_random(fm, env, growable_arg(fm, a, "growable")?);
    "GrowableGenetics.CrossBreed" => |fm, env, t, a| growth::cross_breed(fm, env, growable_arg(fm, a, "growable")?);
    "PlanterBox.ConsumeWater" => |fm, env, t, a| planter::consume_water(fm, env, this_p(t, fm)?, int(a, "amount")?, ent(a, "ignoreEntity")?);
    "PlanterBox.RefreshGrowables" => |fm, env, t, a| planter::refresh_growables(fm, env, this_p(t, fm)?, ent(a, "ignoreEntity")?);
    "PlanterBox.FertilizeGrowables" => |fm, env, t, a| planter::fertilize_growables(fm, env, this_p(t, fm)?);
    "PlanterBox.GetPlantTemperature" => |fm, env, t, a| exposure::planter_plant_temperature(fm, env, this_p(t, fm)?);
    "PlanterBox.GetSunExposure" => |fm, env, t, a| exposure::planter_sun_exposure(fm, env, this_p(t, fm)?);
    "PlanterBox.GetArtificialLightExposure" => |fm, env, t, a| exposure::planter_artificial_light(fm, env, this_p(t, fm)?);
    "PlanterBox.CalculateRainFactor" => |fm, env, t, a| planter::calculate_rain_factor(fm, env, this_p(t, fm)?);
    "PlanterBox.OnPlantRemoved" => |fm, env, t, a| { this_p(t, fm)?; };
}
