//! Convar getters/setters over engine settings (ConVar/Server.cs, Time.cs, Physics.cs, Global.cs).
//! The Unity-side values live in small structs here; the live server's `ConsoleVars` string table
//! is unchanged. Breadth pass: unwired.

use crate::math::Vec3;
use crate::math::mathf::round_to_int;

/// port: ConVar.Server.get_rootFolder — `"server/" + identity`.
#[crate::probe::hit]
pub fn root_folder(identity: &str) -> String {
    format!("server/{identity}")
}

/// port: ConVar.Server.GetServerFolder — the folder path; `create` makes it when missing
/// (`Directory.CreateDirectory`).
#[crate::probe::hit]
pub fn get_server_folder(identity: &str, folder: &str, exists: impl FnOnce(&str) -> bool, create: impl FnOnce(&str)) -> String {
    let text = format!("{}/{folder}", root_folder(identity));
    if exists(&text) {
        return text;
    }
    create(&text);
    text
}

/// `Network.Net.sv`'s flags the server convars expose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetServerFlags {
    pub compression_enabled: bool,
    pub logging: bool,
}

/// port: ConVar.Server.get_compression — false without a server.
#[crate::probe::hit]
pub fn compression(sv: Option<&NetServerFlags>) -> bool {
    sv.is_some_and(|s| s.compression_enabled)
}

/// port: ConVar.Server.get_netlog
#[crate::probe::hit]
pub fn netlog(sv: Option<&NetServerFlags>) -> bool {
    sv.is_some_and(|s| s.logging)
}

/// `UnityEngine.Time`'s settable fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnityTime {
    pub fixed_delta_time: f32,
    pub maximum_delta_time: f32,
    pub time_scale: f32,
}

impl UnityTime {
    /// port: ConVar.Time.get_sv_steps — `RoundToInt(1 / fixedDeltaTime)`.
    #[crate::probe::hit]
    pub fn sv_steps(&self) -> i32 {
        round_to_int((1.0f64 / f64::from(self.fixed_delta_time)) as f32)
    }

    /// port: ConVar.Time.set_sv_steps — clamped to 16..64, steps-per-frame kept.
    #[crate::probe::hit]
    pub fn set_sv_steps(&mut self, value: i32) {
        let value = value.clamp(16, 64);
        let num = self.sv_maxstepsperframe();
        self.fixed_delta_time = (1.0f64 / f64::from(value as f32)) as f32;
        self.set_sv_maxstepsperframe(num);
    }

    /// port: ConVar.Time.get_sv_maxstepsperframe
    #[crate::probe::hit]
    pub fn sv_maxstepsperframe(&self) -> i32 {
        round_to_int((f64::from(self.maximum_delta_time) / f64::from(self.fixed_delta_time)) as f32)
    }

    /// port: ConVar.Time.set_sv_maxstepsperframe — clamped to 2..10.
    #[crate::probe::hit]
    pub fn set_sv_maxstepsperframe(&mut self, value: i32) {
        let value = value.clamp(2, 10);
        self.maximum_delta_time = (f64::from(value as f32) * f64::from(self.fixed_delta_time)) as f32;
    }

    /// port: ConVar.Time.get_timescale
    #[crate::probe::hit]
    pub fn timescale(&self) -> f32 {
        self.time_scale
    }
}

/// `UnityEngine.Physics`' global settings and `ConVar.Physics._currentBounds`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicsSettings {
    pub auto_sync_transforms: bool,
    pub bounce_threshold: f32,
    pub sleep_threshold: f32,
    pub default_solver_iterations: i32,
    pub gravity: Vec3,
    /// `(center, size)`.
    pub current_bounds: (Vec3, Vec3),
}

impl PhysicsSettings {
    /// port: ConVar.Physics.get_autosynctransforms
    #[crate::probe::hit]
    pub fn autosynctransforms(&self) -> bool {
        self.auto_sync_transforms
    }

    /// port: ConVar.Physics.get_bouncethreshold
    #[crate::probe::hit]
    pub fn bouncethreshold(&self) -> f32 {
        self.bounce_threshold
    }

    /// port: ConVar.Physics.get_sleepthreshold
    #[crate::probe::hit]
    pub fn sleepthreshold(&self) -> f32 {
        self.sleep_threshold
    }

    /// port: ConVar.Physics.get_solveriterationcount
    #[crate::probe::hit]
    pub fn solveriterationcount(&self) -> i32 {
        self.default_solver_iterations
    }

    /// port: ConVar.Physics.get_gravity — `gravity.y / -9.81`.
    #[crate::probe::hit]
    pub fn gravity_scale(&self) -> f32 {
        (f64::from(self.gravity.y) / f64::from(-9.81f32)) as f32
    }

    /// port: ConVar.Physics.set_gravity — `(0, value * -9.81, 0)`.
    #[crate::probe::hit]
    pub fn set_gravity_scale(&mut self, value: f32) {
        self.gravity = Vec3::new(0.0, (f64::from(value) * f64::from(-9.81f32)) as f32, 0.0);
    }

    /// port: ConVar.Physics.SetBounds — stored when different.
    #[crate::probe::hit]
    pub fn set_bounds(&mut self, bounds: (Vec3, Vec3)) {
        if self.current_bounds != bounds {
            self.current_bounds = bounds;
        }
    }
}

/// `ConVar.Global._developer`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Developer(pub i32);

impl Developer {
    /// port: ConVar.Global.get_developer
    #[crate::probe::hit]
    pub fn get(&self) -> i32 {
        self.0
    }

    /// port: ConVar.Global.set_developer — every `RustLog.Levels` entry takes the value too.
    #[crate::probe::hit]
    pub fn set(&mut self, value: i32, log_levels: &mut [i32]) {
        self.0 = value;
        log_levels.fill(value);
    }
}
