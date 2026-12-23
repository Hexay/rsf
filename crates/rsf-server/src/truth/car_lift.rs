//! `carlift.json` (`rsf-assets-scan --lift`): what a ModularCarGarage's platform hangs on (its joints, the
//! LiftUp clip's rotation curves on them, the occupant zone's box), into [`super::fields::Fields::car_lift`].

use rsf_physics::{Quat, Vec3, quat, v3};
use rsf_unity::unity::transform::{Local, store};
use serde::Deserialize;

use super::prefabs::Prefabs;
use crate::Error;

pub const FILE: &str = "carlift.json";

#[derive(Deserialize)]
struct JointRow {
    pos: [f32; 3],
    rot: [f32; 4],
    scale: [f32; 3],
    /// `[time, value xyzw, in slope xyzw, out slope xyzw]` per key.
    #[serde(default)]
    curve: Vec<[f32; 13]>,
}

#[derive(Deserialize)]
struct ZoneRow {
    chain: Vec<JointRow>,
    center: [f32; 3],
    size: [f32; 3],
    layers: i32,
}

#[derive(Deserialize)]
struct LiftRow {
    length: f32,
    move_time: f32,
    vehicle_lift: Vec<JointRow>,
    vehicle_lift_pos: Vec<JointRow>,
    occupant_zone: ZoneRow,
}

/// One transform below the entity: its prefab pose and the clip's rotation keys on it, by component.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub bind: Local,
    curve: Option<[Vec<[f32; 4]>; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CarLiftDef {
    /// `vehicleLiftAnim[animName].length`.
    pub length: f32,
    /// `liftMoveTime`.
    pub move_time: f32,
    /// The transforms from the entity's child down to `vehicleLift`, `vehicleLiftPos`, `occupantTrigger`.
    pub vehicle_lift: Vec<Joint>,
    pub vehicle_lift_pos: Vec<Joint>,
    pub occupant_zone: Vec<Joint>,
    pub zone_center: Vec3,
    pub zone_size: Vec3,
    /// `occupantTrigger.interestLayers`.
    pub zone_layers: i32,
}

impl Joint {
    fn new(r: JointRow) -> Self {
        let bind = Local { position: v3(r.pos[0], r.pos[1], r.pos[2]), rotation: quat(r.rot[0], r.rot[1], r.rot[2], r.rot[3]), scale: v3(r.scale[0], r.scale[1], r.scale[2]) };
        let keys = |c: usize| r.curve.iter().map(|k| [k[0], k[1 + c], k[5 + c], k[9 + c]]).collect();
        let curve = (!r.curve.is_empty()).then(|| std::array::from_fn(keys));
        Self { bind, curve }
    }

    /// The local pose the clip leaves at `time`; `None`: never sampled, the prefab's.
    fn at(&self, time: Option<f32>) -> Local {
        let (Some(t), Some(c)) = (time, &self.curve) else { return self.bind };
        let [x, y, z, w] = std::array::from_fn(|i| rsf_farm::curve::evaluate(&c[i], t));
        let q: Quat = quat(x, y, z, w);
        Local { rotation: store(q), ..self.bind }
    }
}

/// `root` and the joints below it with the clip at `time`.
pub fn chain(root: Local, joints: &[Joint], time: Option<f32>) -> Vec<Local> {
    std::iter::once(root).chain(joints.iter().map(|j| j.at(time))).collect()
}

/// Sets the lift data of every prefab the file names.
pub fn apply(prefabs: &mut Prefabs, json: &str) -> Result<(), Error> {
    let rows: std::collections::BTreeMap<String, LiftRow> = serde_json::from_str(json).map_err(|e| format!("{FILE}: {e}"))?;
    for (path, r) in rows {
        let id = prefabs.id_of(&path).ok_or_else(|| format!("{FILE}: no prefab {path}"))?;
        let Some(info) = prefabs.get_mut(id) else { continue };
        let joints = |rows: Vec<JointRow>| rows.into_iter().map(Joint::new).collect();
        let z = r.occupant_zone;
        info.fields.car_lift = Some(Box::new(CarLiftDef {
            length: r.length,
            move_time: r.move_time,
            vehicle_lift: joints(r.vehicle_lift),
            vehicle_lift_pos: joints(r.vehicle_lift_pos),
            occupant_zone: joints(z.chain),
            zone_center: v3(z.center[0], z.center[1], z.center[2]),
            zone_size: v3(z.size[0], z.size[1], z.size[2]),
            zone_layers: z.layers,
        }));
    }
    Ok(())
}
