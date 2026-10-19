//! `ConVar.Server.stability` and `ConVar.Stability` (defaults: convars.json, ConVar/Stability.cs).

/// The stability convars; `ServerConfig::stability`.
#[derive(Debug, Clone, PartialEq)]
pub struct StabilityConvars {
    /// `server.stability`: off, no check or surroundings job is queued or run.
    pub enabled: bool,
    /// `stability.strikes`: re-checks below `collapse` before the kill.
    pub strikes: i32,
    /// `stability.collapse`
    pub collapse: f32,
    /// `stability.accuracy`: smallest stability change that counts as one.
    pub accuracy: f32,
    /// `stability.stabilityqueue`: `RunQueue` budget in ms (see `queue::run_queue`).
    pub stability_queue_ms: f32,
    /// `stability.surroundingsqueue`
    pub surroundings_queue_ms: f32,
    /// `stability.verbose` (accepted; vanilla reads it nowhere in this build).
    pub verbose: i32,
    pub log_stability_death: bool,
    pub log_ground_missing_death: bool,
    pub log_stability_updates: bool,
}

impl Default for StabilityConvars {
    fn default() -> Self {
        Self {
            enabled: true,
            strikes: 10,
            collapse: 0.05,
            accuracy: 0.001,
            stability_queue_ms: 9.0,
            surroundings_queue_ms: 3.0,
            verbose: 0,
            log_stability_death: false,
            log_ground_missing_death: false,
            log_stability_updates: false,
        }
    }
}

impl StabilityConvars {
    /// Whether `name` (without the `+`) is one of these convars.
    pub fn owns(name: &str) -> bool {
        name == "server.stability" || name.starts_with("stability.")
    }

    /// Sets `name` from a command-line value; `Err` names what is wrong.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let float = || value.parse::<f32>().map_err(|e| e.to_string());
        let int = || value.parse::<i32>().map_err(|e| e.to_string());
        let flag = || match value.to_ascii_lowercase().as_str() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err("not a bool".to_owned()),
        };
        match name {
            "server.stability" => self.enabled = flag()?,
            "stability.strikes" => self.strikes = int()?,
            "stability.collapse" => self.collapse = float()?,
            "stability.accuracy" => self.accuracy = float()?,
            "stability.stabilityqueue" => self.stability_queue_ms = float()?,
            "stability.surroundingsqueue" => self.surroundings_queue_ms = float()?,
            "stability.verbose" => self.verbose = int()?,
            "stability.log_stability_death" => self.log_stability_death = flag()?,
            "stability.log_ground_missing_death" => self.log_ground_missing_death = flag()?,
            "stability.log_stability_updates" => self.log_stability_updates = flag()?,
            _ => return Err(format!("unknown setting {name}")),
        }
        Ok(())
    }
}
