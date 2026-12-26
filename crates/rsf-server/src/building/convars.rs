//! The `ConVar.Decay` settings the hammer reads (defaults: ConVar/Decay.cs) and `server.pve`.

use super::defs::grade;

/// `ServerConfig::decay`.
#[derive(Debug, Clone, PartialEq)]
pub struct DecayConvars {
    pub upgrade_wood_enabled: bool,
    pub upgrade_stone_enabled: bool,
    pub upgrade_metal_enabled: bool,
    pub upgrade_hqm_enabled: bool,
    pub build_twig_cost_multiplier: f32,
    pub upgrade_wood_cost_multiplier: f32,
    pub upgrade_stone_cost_multiplier: f32,
    pub upgrade_metal_cost_multiplier: f32,
    pub upgrade_hqm_cost_multiplier: f32,
    /// `DecayEntity.demolish_seconds`
    pub demolish_seconds: i32,
    /// `server.pve`: every decay entity stays demolishable.
    pub pve: bool,
    /// `server.upgrade_keeps_health`: a tiered deployable's upgrade inherits the health fraction.
    pub upgrade_keeps_health: bool,
}

impl Default for DecayConvars {
    fn default() -> Self {
        Self {
            upgrade_wood_enabled: true,
            upgrade_stone_enabled: true,
            upgrade_metal_enabled: true,
            upgrade_hqm_enabled: true,
            build_twig_cost_multiplier: 1.0,
            upgrade_wood_cost_multiplier: 1.0,
            upgrade_stone_cost_multiplier: 1.0,
            upgrade_metal_cost_multiplier: 1.0,
            upgrade_hqm_cost_multiplier: 1.0,
            demolish_seconds: 600,
            pve: false,
            upgrade_keeps_health: true,
        }
    }
}

impl DecayConvars {
    pub fn owns(name: &str) -> bool {
        name == "server.pve"
            || name == "server.upgrade_keeps_health"
            || name == "decayentity.demolish_seconds"
            || name.starts_with("decay.upgrade_")
            || name == "decay.build_twig_cost_multiplier"
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let float = || value.parse::<f32>().map_err(|e| e.to_string());
        let flag = || crate::config::parse_bool(value).ok_or_else(|| "not a bool".to_owned());
        match name {
            "server.pve" => self.pve = flag()?,
            "server.upgrade_keeps_health" => self.upgrade_keeps_health = flag()?,
            "decayentity.demolish_seconds" => {
                self.demolish_seconds = value.parse().map_err(|e| format!("{e}"))?
            }
            "decay.upgrade_wood_enabled" => self.upgrade_wood_enabled = flag()?,
            "decay.upgrade_stone_enabled" => self.upgrade_stone_enabled = flag()?,
            "decay.upgrade_metal_enabled" => self.upgrade_metal_enabled = flag()?,
            "decay.upgrade_hqm_enabled" => self.upgrade_hqm_enabled = flag()?,
            "decay.build_twig_cost_multiplier" => self.build_twig_cost_multiplier = float()?,
            "decay.upgrade_wood_cost_multiplier" => self.upgrade_wood_cost_multiplier = float()?,
            "decay.upgrade_stone_cost_multiplier" => self.upgrade_stone_cost_multiplier = float()?,
            "decay.upgrade_metal_cost_multiplier" => self.upgrade_metal_cost_multiplier = float()?,
            "decay.upgrade_hqm_cost_multiplier" => self.upgrade_hqm_cost_multiplier = float()?,
            _ => return Err(format!("unknown setting {name}")),
        }
        Ok(())
    }

    /// port: ConVar.Decay.GetCostMultiplier
    #[crate::probe::hit]
    pub fn cost_multiplier(&self, g: i32) -> f32 {
        match g {
            grade::TWIGS => self.build_twig_cost_multiplier,
            grade::WOOD => self.upgrade_wood_cost_multiplier,
            grade::STONE => self.upgrade_stone_cost_multiplier,
            grade::METAL => self.upgrade_metal_cost_multiplier,
            grade::TOP_TIER => self.upgrade_hqm_cost_multiplier,
            _ => 1.0,
        }
    }

    /// port: ConVar.Decay.CanUpgradeToGrade
    #[crate::probe::hit]
    pub fn can_upgrade_to(&self, g: i32) -> bool {
        match g {
            grade::WOOD => self.upgrade_wood_enabled,
            grade::STONE => self.upgrade_stone_enabled,
            grade::METAL => self.upgrade_metal_enabled,
            grade::TOP_TIER => self.upgrade_hqm_enabled,
            _ => true,
        }
    }
}
