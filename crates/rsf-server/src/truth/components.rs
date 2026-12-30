//! components.json (the extractor's `ComponentDump`): per entity prefab, `BaseEntity.bounds` and
//! the gameplay components besides the entity — `ResourceDispenser`, `Spawnable`, and the
//! `DecorComponent` / `TreeMarkerData` / `StagedDestructionEntityInfo` / `RandomItemDispenser`
//! prefab attributes.

use serde_json::Value;

use super::Prefabs;
use super::fields::ref_name;
use crate::Error;
use rsf_physics::vanilla::Bounds;

/// `ResourceDispenser.GatherType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GatherType {
    Tree = 0,
    Ore = 1,
    Flesh = 2,
}

/// `ResourceDispenser`'s serialized fields; amounts are the prefab's (`startAmount`).
#[derive(Debug, Clone, Default)]
pub struct DispenserInfo {
    pub gather_type: Option<GatherType>,
    /// `containedItems`: (item shortname, amount).
    pub contained: Vec<(String, f32)>,
    pub finish_bonus: Vec<(String, f32)>,
    pub max_destroy_fraction_for_finish_bonus: f32,
    pub force_full_finish_bonus: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Components {
    pub dispenser: Option<DispenserInfo>,
    /// `Spawnable.Population`'s asset name.
    pub population: Option<String>,
    /// `StagedDestructionEntityInfo.Stages[].Health`, in stage order.
    pub stages: Vec<f32>,
    /// An `OreHotSpot` prefab's `SphereCollider.radius`.
    pub hotspot_radius: Option<f32>,
    /// `DecorComponent`s and `TreeMarkerData`, as dumped (`$type` tagged).
    pub decor: Vec<Value>,
    pub tree_markers: Option<Value>,
    /// A `Workbench`'s `TriggerWorkbench` box (newer dumps only; see `craft::workbench`).
    pub workbench_trigger: Option<TriggerBox>,
    /// The `RandomItemDispenser` prefab attribute (collectibles, growables).
    pub random_items: Option<RandomItems>,
    /// A mountable's anchor and dismount points (newer dumps only).
    pub mount: Option<super::vehicle_parts::MountParts>,
    /// A train car's `TriggerTrainCollisions`.
    pub train_ends: Vec<super::train_ends::TrainEnd>,
    pub hurt_triggers: Vec<super::vehicle_parts::HurtTrigger>,
    pub flag_toggles: Vec<super::vehicle_parts::FlagToggle>,
    /// Every Rigidbody (`truth::rigidbody`; path `""` = root): colliders under one sit in the dynamic pruner (dumps since 2026-11-24).
    pub rigidbodies: Vec<super::rigidbody::Body>,
    /// A ground vehicle's `waterloggedPoint` in prefab space (newer dumps only).
    pub waterlogged: Option<rsf_physics::Vec3>,
    /// A submarine's `torpedoFiringPoint` pose in prefab space (newer dumps only).
    pub torpedo_point: Option<(rsf_physics::Vec3, rsf_physics::Quat)>,
    /// The attack heli's Transform fields (`AttackHeli*` dumps: `rocketMuzzlePositions`,
    /// `left/rightFlareLaunchPos`, the turret's nodes) as prefab-space poses, by field name.
    pub named_poses: Vec<(String, Vec<(rsf_physics::Vec3, rsf_physics::Quat)>)>,
    /// `TriggerParent`s (newer dumps only).
    pub parent_triggers: Vec<super::parent_triggers::ParentTrigger>,
    /// A BallistaGun's (Cannon, Mortar) named nodes and collider (newer dumps only).
    pub ballista: Option<super::ballista_nodes::BallistaNodes>,
    /// A balloon equipment's `HealthThresholdToggle.entries` (newer dumps only).
    pub thresholds: Vec<super::hab_equipment::Threshold>,
    /// The prefab carries an `NPCNetworking` (newer dumps only).
    pub npc_networking: bool,
    /// Its index in `BaseEntity.Components` (`$componentIndex`, dumps since 2026-11-23).
    pub npc_networking_index: Option<u32>,
    /// The `WorldSpline`s under the prefab (worldsplines.json: a pool table's walking spline).
    pub world_splines: Vec<super::world_splines::PrefabSpline>,
    /// Every other `TriggerBase` (tools/truth TriggerDump; dumps since 2026-12-02), as dumped: fields plus `$path`,
    /// `$inactiveSelf`, `$enabled`, `$interestLayers`, `$colliders` in prefab space.
    pub triggers: Vec<Value>,
    /// `triggers` typed (`truth::triggers`).
    pub trigger_records: Vec<super::triggers::TriggerRecord>,
    /// The prefab root's `localScale` (`$rootScale`; the load fails when a prefab with trigger
    /// records lacks it, its only reader being `entity::trigger_frame`).
    pub root_scale: rsf_physics::Vec3,
}

impl Components {
    /// The first TriggerDump record of type `ty` (e.g. a constructable's `PlayerDetectionTrigger`).
    pub fn trigger(&self, ty: &str) -> Option<&Value> {
        self.triggers.iter().find(|t| t.get("$type").and_then(Value::as_str) == Some(ty))
    }
}

/// `RandomItemDispenser`: `Chances` in order, `OnlyAwardOne`.
#[derive(Debug, Clone, Default)]
pub struct RandomItems {
    pub chances: Vec<RandomChance>,
    pub only_award_one: bool,
}

/// `RandomItemDispenser.RandomItemChance`.
#[derive(Debug, Clone, Default)]
pub struct RandomChance {
    /// Item shortname.
    pub item: String,
    pub amount: i32,
    pub chance: f32,
    pub ignore_in_tutorial: bool,
}

fn random_items(c: &Value) -> RandomItems {
    let chances = c
        .get("Chances")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    Some(RandomChance {
                        item: ref_name(r.get("Item")?.as_str()?).to_owned(),
                        amount: num(r, "Amount")? as i32,
                        chance: num(r, "Chance")?,
                        ignore_in_tutorial: r.get("IgnoreInTutorial").and_then(Value::as_bool) == Some(true),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    RandomItems {
        chances,
        only_award_one: c.get("OnlyAwardOne").and_then(Value::as_bool) != Some(false),
    }
}

/// A trigger's `BoxCollider` in prefab space: `center`, `size` and the collider's rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerBox {
    pub center: rsf_physics::Vec3,
    pub size: rsf_physics::Vec3,
    pub rotation: rsf_physics::Quat,
}

fn trigger_box(c: &Value) -> Option<TriggerBox> {
    let r = c.get("rotation");
    let q = |k: &str, d: f32| r.and_then(|r| num(r, k)).unwrap_or(d);
    Some(TriggerBox {
        center: vec3(c.get("center")?)?,
        size: vec3(c.get("size")?)?,
        rotation: rsf_physics::quat(q("x", 0.0), q("y", 0.0), q("z", 0.0), q("w", 1.0)),
    })
}

pub(super) fn vec3(v: &Value) -> Option<rsf_physics::Vec3> {
    let c = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
    Some(rsf_physics::v3(c("x")?, c("y")?, c("z")?))
}

fn num(v: &Value, key: &str) -> Option<f32> {
    match v.get(key)? {
        Value::Number(n) => n.as_f64().map(|x| x as f32),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn amounts(v: &Value, key: &str) -> Vec<(String, f32)> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|i| {
                    Some((
                        ref_name(i.get("itemDef")?.as_str()?).to_owned(),
                        num(i, "amount")?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn gather_type(v: &Value) -> Option<GatherType> {
    match v.get("gatherType")? {
        Value::String(s) => match s.as_str() {
            "Tree" => Some(GatherType::Tree),
            "Ore" => Some(GatherType::Ore),
            "Flesh" => Some(GatherType::Flesh),
            _ => None,
        },
        Value::Number(n) => match n.as_i64()? {
            0 => Some(GatherType::Tree),
            1 => Some(GatherType::Ore),
            2 => Some(GatherType::Flesh),
            _ => None,
        },
        _ => None,
    }
}

fn parse_components(list: &[Value]) -> Components {
    let mut out = Components::default();
    for c in list {
        match c.get("$type").and_then(Value::as_str).unwrap_or_default() {
            "ResourceDispenser" | "HumanBodyResourceDispenser" if out.dispenser.is_none() => {
                out.dispenser = Some(DispenserInfo {
                    gather_type: gather_type(c),
                    contained: amounts(c, "containedItems"),
                    finish_bonus: amounts(c, "finishBonus"),
                    max_destroy_fraction_for_finish_bonus: num(
                        c,
                        "maxDestroyFractionForFinishBonus",
                    )
                    .unwrap_or(0.2),
                    force_full_finish_bonus: c
                        .get("forceFullFinishBonus")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                });
            }
            "Spawnable" => {
                out.population = c
                    .get("Population")
                    .and_then(Value::as_str)
                    .map(|p| ref_name(p).to_owned());
            }
            "StagedDestructionEntityInfo" => {
                out.stages = c
                    .get("Stages")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|s| num(s, "Health")).collect())
                    .unwrap_or_default();
            }
            // The root's (`GetComponent<SphereCollider>`), not the child "Collision" one.
            "SphereCollider" if c.get("$path").and_then(Value::as_str) == Some("") => {
                out.hotspot_radius = num(c, "radius");
            }
            "Rigidbody" => out.rigidbodies.extend(super::rigidbody::parse(c)),
            "TreeMarkerData" => out.tree_markers = Some(c.clone()),
            "TriggerWorkbench" if c.get("$colliders").is_none() => out.workbench_trigger = trigger_box(c),
            "RandomItemDispenser" => out.random_items = Some(random_items(c)),
            "MountPoints" => out.mount = Some(super::vehicle_parts::mount_parts(c)),
            "Waterlogged" => out.waterlogged = super::vehicle_parts::vec3(c.get("position")),
            "TorpedoFiringPoint" => out.torpedo_point = super::vehicle_parts::pose(c),
            "TriggerHurtNotChild" => out.hurt_triggers.extend(super::vehicle_parts::hurt_trigger(c)),
            "EntityFlag_Toggle" => out.flag_toggles.extend(super::vehicle_parts::flag_toggle(c)),
            "BallistaNodes" => out.ballista = super::ballista_nodes::parse(c),
            "HealthThresholds" => out.thresholds = super::hab_equipment::parse_thresholds(c).unwrap_or_default(),
            "NPCNetworking" => {
                out.npc_networking = true;
                out.npc_networking_index = c.get("$componentIndex").and_then(Value::as_u64).map(|i| i as u32);
            }
            t if t.starts_with("AttackHeli") || t == "TurretMuzzle" || t.ends_with("Nodes") => out.named_poses.extend(super::vehicle_parts::named_poses(c)),
            "TriggerParent" | "TriggerParentEnclosed" | "TriggerParentDelayedExit" | "TriggerParentElevator" => {
                out.parent_triggers.extend(super::parent_triggers::parse(c))
            }
            "TriggerParentExclusion" => {
                out.parent_triggers.extend(super::parent_triggers::parse(c));
                out.triggers.push(c.clone());
            }
            t if t.starts_with("Decor") => out.decor.push(c.clone()),
            "TriggerTrainCollisions" => {
                out.train_ends.extend(super::train_ends::parse(c));
                out.triggers.push(c.clone());
            }
            _ if c.get("$interestLayers").is_some() => out.triggers.push(c.clone()),
            _ => {}
        }
    }
    out.trigger_records = super::triggers::parse(&out.triggers);
    out
}

/// Merges components.json into `prefabs`: bounds and components per prefab id. Returns its
/// `resourceGatherItemConfig` (`truth::gather_items`).
pub fn apply(json: &str, prefabs: &mut Prefabs) -> Result<Option<Value>, Error> {
    let root: Value = serde_json::from_str(json).map_err(|e| format!("components.json: {e}"))?;
    let list = root
        .get("prefabs")
        .and_then(Value::as_array)
        .ok_or("components.json: no prefabs list")?;
    for rec in list {
        let Some(id) = rec.get("prefabID").and_then(Value::as_u64) else {
            continue;
        };
        let Some(info) = prefabs.get_mut(id as u32) else {
            continue;
        };
        let text = |k: &str| rec.get(k).and_then(Value::as_str).map(str::to_owned);
        info.network_range = text("networkRange");
        info.position_tick = rec.get("syncPosition").and_then(Value::as_bool).filter(|s| *s).map(|_| {
            let rate = rec.get("positionTickRate").and_then(Value::as_f64).unwrap_or(0.1) as f32;
            (rate, rec.get("positionTickFixedTime").and_then(Value::as_bool).unwrap_or(false))
        });
        info.impact_effect = text("impactEffect");
        info.global_broadcast = text("globalBroadcast").map(|b| crate::entity::visibility::global_network_group(&b));
        info.global_network_behavior = rec.get("globalNetworkBehavior").and_then(Value::as_i64).map(|v| v as i32);
        info.global_building_block = rec.get("globalBuildingBlock").and_then(Value::as_bool);
        info.has_brain = rec.get("HasBrain").and_then(Value::as_bool);
        info.bounds = rec.get("bounds").and_then(|b| {
            Some(Bounds {
                center: vec3(b.get("center")?)?,
                extents: vec3(b.get("extents")?)?,
            })
        });
        if let Some(c) = rec.get("components").and_then(Value::as_array) {
            info.components = parse_components(c);
        }
        info.components.root_scale = match rec.get("$rootScale").and_then(vec3) {
            Some(s) => s,
            None if info.components.trigger_records.is_empty() => rsf_physics::Vec3::ONE,
            None => return Err(format!("components.json: prefab {id} has triggers but no $rootScale (pre-truthdata7 install)").into()),
        };
    }
    Ok(root.get("resourceGatherItemConfig").cloned())
}
