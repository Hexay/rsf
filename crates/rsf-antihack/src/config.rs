//! The convars the movement checks read, with vanilla's defaults (ConVar/AntiHack.cs,
//! ConVar/Player.cs). `apply` takes live `name → value` text, e.g. an oracle trace's header.

/// Vanilla's ConVar.AntiHack (the movement subset) and ConVar.Player.tickrate_cl.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub userlevel: i32,
    pub admincheat: bool,
    pub enforcementlevel: i32,
    pub forceposition: bool,
    pub modelstate: bool,
    pub maxdeltatime: f32,
    pub relaxationrate: f32,
    pub relaxationpause: f32,
    pub maxviolation: f32,
    pub terrain_protection: i32,
    pub terrain_timeslice: i32,
    pub terrain_padding: f32,
    pub terrain_vehicle_seat_padding: f32,
    pub terrain_penalty: f32,
    pub terrain_kill: bool,
    pub terrain_check_geometry: bool,
    pub noclip_protection: i32,
    pub noclip_reject: bool,
    pub noclip_penalty: f32,
    pub noclip_margin: f32,
    pub noclip_margin_dismount: f32,
    pub noclip_backtracking: f32,
    pub noclip_stepsize: f32,
    pub noclip_maxsteps: i32,
    pub speedhack_protection: i32,
    pub speedhack_reject: bool,
    pub speedhack_penalty: f32,
    pub speedhack_forgiveness: f32,
    pub speedhack_forgiveness_inertia: f32,
    pub speedhack_slopespeed: f32,
    pub speedhack_water_threshold: f32,
    pub flyhack_protection: i32,
    pub flyhack_reject: bool,
    pub flyhack_penalty: f32,
    pub flyhack_forgiveness_vertical: f32,
    pub flyhack_forgiveness_vertical_inertia: f32,
    pub flyhack_forgiveness_horizontal: f32,
    pub flyhack_forgiveness_horizontal_inertia: f32,
    pub flyhack_extrusion: f32,
    pub flyhack_margin: f32,
    pub flyhack_stepsize: f32,
    pub flyhack_maxsteps: i32,
    pub mesh_inside_check_distance: f32,
    pub tick_max_distance: f32,
    pub tick_max_distance_falling: f32,
    pub tick_max_distance_parented: f32,
    pub tick_buffer_preventions: bool,
    pub tick_buffer_noclip_threshold: f32,
    pub tick_buffer_reject_threshold: f32,
    pub tick_buffer_server_lag_threshold: f32,
    pub tick_distance_forgiveness: f32,
    pub tickrate_cl: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            userlevel: 2,
            admincheat: true,
            enforcementlevel: 1,
            forceposition: true,
            modelstate: true,
            maxdeltatime: 1.0,
            relaxationrate: 0.1,
            relaxationpause: 10.0,
            maxviolation: 100.0,
            terrain_protection: 1,
            terrain_timeslice: 64,
            terrain_padding: 0.3,
            terrain_vehicle_seat_padding: 0.3,
            terrain_penalty: 100.0,
            terrain_kill: true,
            terrain_check_geometry: false,
            noclip_protection: 3,
            noclip_reject: true,
            noclip_penalty: 0.0,
            noclip_margin: 0.16,
            noclip_margin_dismount: 0.22,
            noclip_backtracking: 0.01,
            noclip_stepsize: 0.1,
            noclip_maxsteps: 15,
            speedhack_protection: 3,
            speedhack_reject: true,
            speedhack_penalty: 0.0,
            speedhack_forgiveness: 2.0,
            speedhack_forgiveness_inertia: 10.0,
            speedhack_slopespeed: 10.0,
            speedhack_water_threshold: 0.4,
            flyhack_protection: 3,
            flyhack_reject: true,
            flyhack_penalty: 100.0,
            flyhack_forgiveness_vertical: 1.0,
            flyhack_forgiveness_vertical_inertia: 7.0,
            flyhack_forgiveness_horizontal: 1.5,
            flyhack_forgiveness_horizontal_inertia: 10.0,
            flyhack_extrusion: 2.0,
            flyhack_margin: 0.1,
            flyhack_stepsize: 0.1,
            flyhack_maxsteps: 15,
            mesh_inside_check_distance: 50.0,
            tick_max_distance: 1.1,
            tick_max_distance_falling: 4.0,
            tick_max_distance_parented: 3.0,
            tick_buffer_preventions: true,
            tick_buffer_noclip_threshold: 2.0,
            tick_buffer_reject_threshold: 3.0,
            tick_buffer_server_lag_threshold: 0.3,
            tick_distance_forgiveness: 5.0,
            tickrate_cl: 32,
        }
    }
}

macro_rules! fields {
    ($m:ident) => {
        $m!(
            userlevel,
            admincheat,
            enforcementlevel,
            forceposition,
            modelstate,
            maxdeltatime,
            relaxationrate,
            relaxationpause,
            maxviolation,
            terrain_protection,
            terrain_timeslice,
            terrain_padding,
            terrain_vehicle_seat_padding,
            terrain_penalty,
            terrain_kill,
            terrain_check_geometry,
            noclip_protection,
            noclip_reject,
            noclip_penalty,
            noclip_margin,
            noclip_margin_dismount,
            noclip_backtracking,
            noclip_stepsize,
            noclip_maxsteps,
            speedhack_protection,
            speedhack_reject,
            speedhack_penalty,
            speedhack_forgiveness,
            speedhack_forgiveness_inertia,
            speedhack_slopespeed,
            speedhack_water_threshold,
            flyhack_protection,
            flyhack_reject,
            flyhack_penalty,
            flyhack_forgiveness_vertical,
            flyhack_forgiveness_vertical_inertia,
            flyhack_forgiveness_horizontal,
            flyhack_forgiveness_horizontal_inertia,
            flyhack_extrusion,
            flyhack_margin,
            flyhack_stepsize,
            flyhack_maxsteps,
            mesh_inside_check_distance,
            tick_max_distance,
            tick_max_distance_falling,
            tick_max_distance_parented,
            tick_buffer_preventions,
            tick_buffer_noclip_threshold,
            tick_buffer_reject_threshold,
            tick_buffer_server_lag_threshold,
            tick_distance_forgiveness
        )
    };
}

impl Config {
    /// Sets each field from `antihack.<field>` (and `player.tickrate_cl`) in `lookup`. Returns the
    /// names whose text did not parse.
    pub fn apply(&mut self, lookup: impl Fn(&str) -> Option<String>) -> Vec<String> {
        let mut bad = Vec::new();
        macro_rules! set {
            ($($f:ident),*) => {$(
                if let Some(text) = lookup(concat!("antihack.", stringify!($f))) {
                    match text.trim().parse() {
                        Ok(v) => self.$f = v,
                        Err(_) => bad.push(stringify!($f).to_string()),
                    }
                }
            )*};
        }
        fields!(set);
        if let Some(v) = lookup("player.tickrate_cl").and_then(|t| t.trim().parse().ok()) {
            self.tickrate_cl = v;
        }
        bad
    }

    /// The fields that differ from `other`, as `name: ours vs theirs`.
    pub fn diff(&self, other: &Config) -> Vec<String> {
        let mut out = Vec::new();
        macro_rules! cmp {
            ($($f:ident),*) => {$(
                if self.$f != other.$f {
                    out.push(format!("{}: {:?} vs {:?}", stringify!($f), self.$f, other.$f));
                }
            )*};
        }
        fields!(cmp);
        if self.tickrate_cl != other.tickrate_cl {
            out.push(format!(
                "tickrate_cl: {} vs {}",
                self.tickrate_cl, other.tickrate_cl
            ));
        }
        out
    }

    /// `BasePlayer.NoClipRadius(noclip_margin)` (BasePlayer.cs:17158).
    pub fn noclip_radius(&self) -> f32 {
        crate::PLAYER_RADIUS - self.noclip_margin
    }
}
