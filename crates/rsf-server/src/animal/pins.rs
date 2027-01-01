//! The `animals` section of `rsf.pins` (gather::pins): what a recording's animals did, read off
//! vanilla's stream by tools/replay (`animals.rs`). Times are seconds after the first player's
//! FinishLoading (`puppet::on_enter_game`).

use serde::Deserialize;

/// One animal's pinned life: its brain (`FSMComponent`, `RustNavMeshAgent`) rolls with
/// `UnityEngine.Random`, so where it went and what it played are replayed, not simulated.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AnimalPin {
    pub uid: u64,
    /// Its pose and group when the life began; `None`: no viewer saw it then (it waits in Limbo).
    #[serde(default)]
    pub start: Option<Step>,
    /// Every pose vanilla sent after that, in time order.
    #[serde(default)]
    pub track: Vec<Step>,
    /// When vanilla's viewers lost it (`EntityDestroy` from a group switch): it goes to Limbo.
    #[serde(default)]
    pub leaves: Vec<f64>,
    #[serde(default)]
    pub regroups: Vec<Regroup>,
    /// Its group switches before its first sighting, each sent to nobody.
    #[serde(default)]
    pub unseen: Vec<Regroup>,
    /// Animation RPCs (`RootMotionPlayer`'s `CL_PlayMontage*` / `CL_StopMontage`).
    #[serde(default)]
    pub rpcs: Vec<RpcPin>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Step {
    pub t: f64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// From a snapshot (`Entities`): its group then, and a `SendNetworkUpdate`; else an
    /// `EntityPosition`.
    #[serde(default)]
    pub group: Option<u32>,
    /// A snapshot's recipient (userid; 0 unknown): the step is that viewer's delivery only.
    #[serde(default)]
    pub viewer: u64,
    /// Vanilla sent it from its network cache (unordered): no `SendNetworkUpdate` ran since.
    #[serde(default)]
    pub cached: bool,
    /// Its viewer's join snapshot (sent between its Ready and FinishLoading).
    #[serde(default)]
    pub join: bool,
    /// A snapshot's send frame `Time.time` (captures since fix-tapframes): delivered on that frame.
    #[serde(default)]
    pub tt: Option<f32>,
    /// A snapshot's `NPCTargetState`: vanilla's brain-computed look direction and swim depth.
    #[serde(default)]
    pub look: Option<[f32; 3]>,
    #[serde(default)]
    pub swim: Option<f32>,
    /// A snapshot's `BaseEntity.flags`; a puppet takes its brain's networked bits ([`brain_flags`]).
    #[serde(default)]
    pub flags: Option<i32>,
}

/// The flags a critter's or swimming NPC's FSM sets (`SetNetworkedFlag`): CritterAnimal's
/// Interested (Reserved8) and Deactivated (Reserved12), SwimmingNPC's Deactivated (Reserved12).
pub fn brain_flags(p: &crate::truth::PrefabInfo) -> i32 {
    use crate::base::flags::{RESERVED8, RESERVED12};
    if p.is("CritterAnimal") {
        RESERVED8 | RESERVED12
    } else if p.is("SwimmingNPC") {
        RESERVED12
    } else {
        0
    }
}

/// A `GroupChange` vanilla sent, to no viewer too (tools/replay `Regroup`): a switch without a
/// snapshot, whose destroys are the viewers losing it, not a leave.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Regroup {
    pub t: f64,
    pub group: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RpcPin {
    pub t: f64,
    /// StringPool id, as sent.
    pub name: u32,
    /// Hex.
    #[serde(default)]
    pub args: String,
    /// Its send frame's `Time.time`, as [`Step::tt`].
    #[serde(default)]
    pub tt: Option<f32>,
}

/// `State_AnimalBite.DoDamage`: `target.OnAttacked(Damage, DamageType, owner)`; with `attacker`
/// 0, `State_EatFood`'s `corpse.Hurt(damage)` on the corpse `target` (bite::eat).
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct BitePin {
    pub t: f64,
    pub attacker: u64,
    /// Net id of the target; 0: the player (vanilla's player ids are not ours).
    pub target: u64,
    /// With `target` 0: the player with this userid (several replayed players); 0: the first.
    #[serde(default)]
    pub userid: u64,
    pub damage: f32,
    pub damage_type: usize,
    /// An eat's corpse position in the recording (finds a corpse spawned with another id here);
    /// a player bite's victim position.
    #[serde(default)]
    pub pos: Option<[f32; 3]>,
    /// With `target` 0: the victim's net id in vanilla; 0 unknown.
    #[serde(default)]
    pub victim: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AnimalPins {
    #[serde(default)]
    pub pins: Vec<AnimalPin>,
    #[serde(default)]
    pub bites: Vec<BitePin>,
    #[serde(default)]
    pub eggs: Vec<super::chicken::EggPin>,
}

pub fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .filter_map(|i| u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok())
        .collect()
}
