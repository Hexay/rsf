//! `ConVar.Server`'s plant variables, set live from the console (`conn::convars`).

use bevy_ecs::prelude::*;
use rsf_farm::model::Convars;

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FarmConvars(pub Convars);

impl FarmConvars {
    pub fn owns(name: &str) -> bool {
        matches!(
            name,
            "server.planttick"
                | "server.planttickscale"
                | "server.useminimumplantcondition"
                | "server.nonplanterdeathchancepertick"
                | "server.optimalplanterqualitysaturation"
                | "server.plantlightdetection"
        )
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let float = || value.parse::<f32>().map_err(|e| e.to_string());
        let flag = || crate::config::parse_bool(value).ok_or_else(|| "not a bool".to_owned());
        let c = &mut self.0;
        match name {
            "server.planttick" => c.planttick = float()?,
            "server.planttickscale" => c.planttickscale = float()?,
            "server.useminimumplantcondition" => c.use_minimum_plant_condition = flag()?,
            "server.nonplanterdeathchancepertick" => c.non_planter_death_chance_per_tick = float()?,
            "server.optimalplanterqualitysaturation" => c.optimal_planter_quality_saturation = float()?,
            "server.plantlightdetection" => c.plant_light_detection = flag()?,
            _ => {}
        }
        Ok(())
    }
}
