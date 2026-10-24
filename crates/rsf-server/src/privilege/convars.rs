//! The `ConVar.Decay` upkeep and decay settings (defaults: ConVar/Decay.cs, convars.json); the
//! upgrade ones are `building::convars::DecayConvars`.

/// `ServerConfig::upkeep`.
#[derive(Debug, Clone, PartialEq)]
pub struct UpkeepConvars {
    pub tick: f32,
    pub scale: f32,
    pub upkeep: bool,
    pub upkeep_period_minutes: f32,
    pub upkeep_grief_protection: f32,
    pub upkeep_heal_scale: f32,
    pub upkeep_inside_decay_scale: f32,
    pub outside_test_range: f32,
    pub delay_override: f32,
    /// `delay_twig`, `delay_wood`, `delay_stone`, `delay_metal`, `delay_toptier` (hours).
    pub delay: [f32; 5],
    pub duration_override: f32,
    /// `duration_twig` … `duration_toptier` (hours).
    pub duration: [f32; 5],
    /// `bracket_{0,1,2}_blockcount`.
    pub block_count: [i32; 3],
    /// `bracket_{0..3}_costfraction`.
    pub cost_fraction: [f32; 4],
    pub use_door_upkeep_brackets: bool,
    pub door_count: [i32; 3],
    pub door_fraction: [f32; 4],
    pub group_scaling: bool,
    pub group_window_hours: f32,
    /// `upkeep_group_tier_{0,1}_playercount`.
    pub group_tier_count: [i32; 2],
    /// `upkeep_group_tier_{0,1,2}_increase`.
    pub group_tier_increase: [f32; 3],
    pub group_max_multiplier: f32,
    pub group_count_locks: bool,
    pub group_history_max: i32,
    pub lock_min_users: i32,
    pub high_wall_upkeep: f32,
}

impl Default for UpkeepConvars {
    fn default() -> Self {
        Self {
            tick: 600.0,
            scale: 1.0,
            upkeep: true,
            upkeep_period_minutes: 1440.0,
            upkeep_grief_protection: 1440.0,
            upkeep_heal_scale: 1.0,
            upkeep_inside_decay_scale: 0.1,
            outside_test_range: 50.0,
            delay_override: 0.0,
            delay: [0.0; 5],
            duration_override: 0.0,
            duration: [1.0, 3.0, 5.0, 8.0, 12.0],
            block_count: [15, 50, 125],
            cost_fraction: [0.1, 0.15, 0.2, 0.333],
            use_door_upkeep_brackets: false,
            door_count: [15, 50, 125],
            door_fraction: [0.1, 0.15, 0.2, 0.333],
            group_scaling: true,
            group_window_hours: 24.0,
            group_tier_count: [4, 6],
            group_tier_increase: [0.0, 0.02, 0.04],
            group_max_multiplier: 3.0,
            group_count_locks: true,
            group_history_max: 256,
            lock_min_users: 2,
            high_wall_upkeep: 0.2,
        }
    }
}

const GRADES: [&str; 5] = ["twig", "wood", "stone", "metal", "toptier"];

impl UpkeepConvars {
    pub fn owns(name: &str) -> bool {
        name.starts_with("decay.") && !crate::building::convars::DecayConvars::owns(name)
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let f = || value.parse::<f32>().map_err(|e| e.to_string());
        let i = || value.parse::<i32>().map_err(|e| e.to_string());
        let b = || crate::config::parse_bool(value).ok_or_else(|| "not a bool".to_owned());
        let key = name.strip_prefix("decay.").unwrap_or(name);
        let indexed = |prefix: &str, suffix: &str| -> Option<usize> {
            let n = key.strip_prefix(prefix)?.strip_suffix(suffix)?;
            n.parse().ok()
        };
        if let Some(g) = key
            .strip_prefix("delay_")
            .and_then(|g| GRADES.iter().position(|x| *x == g))
        {
            self.delay[g] = f()?;
            return Ok(());
        }
        if let Some(g) = key
            .strip_prefix("duration_")
            .and_then(|g| GRADES.iter().position(|x| *x == g))
        {
            self.duration[g] = f()?;
            return Ok(());
        }
        match key {
            "tick" => self.tick = f()?,
            "scale" => self.scale = f()?,
            "upkeep" => self.upkeep = b()?,
            "upkeep_period_minutes" => self.upkeep_period_minutes = f()?,
            "upkeep_grief_protection" => self.upkeep_grief_protection = f()?,
            "upkeep_heal_scale" => self.upkeep_heal_scale = f()?,
            "upkeep_inside_decay_scale" => self.upkeep_inside_decay_scale = f()?,
            "outside_test_range" => self.outside_test_range = f()?,
            "delay_override" => self.delay_override = f()?,
            "duration_override" => self.duration_override = f()?,
            "use_door_upkeep_brackets" => self.use_door_upkeep_brackets = b()?,
            "upkeep_group_scaling" => self.group_scaling = b()?,
            "upkeep_group_window_hours" => self.group_window_hours = f()?,
            "upkeep_group_tier_2_increase" => self.group_tier_increase[2] = f()?,
            "upkeep_group_max_multiplier" => self.group_max_multiplier = f()?,
            "upkeep_group_count_locks" => self.group_count_locks = b()?,
            "upkeep_group_history_max" => self.group_history_max = i()?,
            "upkeep_lock_min_users" => self.lock_min_users = i()?,
            "high_wall_upkeep" => self.high_wall_upkeep = f()?,
            "debug" => {}
            _ => {
                if let Some(n) = indexed("bracket_", "_blockcount").filter(|&n| n < 3) {
                    self.block_count[n] = i()?;
                } else if let Some(n) = indexed("bracket_", "_costfraction").filter(|&n| n < 4) {
                    self.cost_fraction[n] = f()?;
                } else if let Some(n) = indexed("bracket_", "_doorcount").filter(|&n| n < 3) {
                    self.door_count[n] = i()?;
                } else if let Some(n) = indexed("bracket_", "_doorfraction").filter(|&n| n < 4) {
                    self.door_fraction[n] = f()?;
                } else if let Some(n) =
                    indexed("upkeep_group_tier_", "_playercount").filter(|&n| n < 2)
                {
                    self.group_tier_count[n] = i()?;
                } else if let Some(n) =
                    indexed("upkeep_group_tier_", "_increase").filter(|&n| n < 2)
                {
                    self.group_tier_increase[n] = f()?;
                } else {
                    return Err(format!("unknown setting {name}"));
                }
            }
        }
        Ok(())
    }

    /// `upkeep_period_minutes` (`BuildingPrivlidge.CalculateUpkeepPeriodMinutes`).
    pub fn period_minutes(&self) -> f32 {
        self.upkeep_period_minutes
    }
}
