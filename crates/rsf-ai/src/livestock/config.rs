//! `LivestockAnimal`'s flags, enums, `ConVar.Livestock` and the prefab's serialized fields.

/// `BaseEntity.Flags` the class reads.
pub mod flags {
    pub const LEADING: u32 = 0x8000; // Reserved7
    pub const GRAZING: u32 = 0x10000; // Reserved8
    pub const CALVING: u32 = 0x40000; // Reserved10
    pub const SLEEPING: u32 = 0x80000; // Reserved11
    pub const DRINKING: u32 = 0x400000; // Reserved13
    pub const RESTING: u32 = 0x4000000; // Reserved14
    pub const LEADABLE: u32 = 0x10000000; // Reserved16
    pub const LYING_IN: u32 = 0x20000000; // Reserved17
    pub const FRISKY: u32 = 0x8000000; // Reserved15
    pub const BUSY: u32 = 0x2000;
}

/// `LivestockAnimal.DayActivity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayActivity {
    Idling,
    Grazing,
    Resting,
    Other,
}

/// `Enum.GetValues(typeof(DayActivity)).Length`.
pub const DAY_ACTIVITY_COUNT: usize = 4;

/// `LivestockAnimal.AgeStage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgeStage {
    Infant,
    #[default]
    Adult,
}

/// `LivestockAnimal.SexForm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SexForm {
    #[default]
    Either,
    Female,
    Male,
}

/// `LivestockAnimal.Need` (index into `needs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Fullness,
    PersonalSpace,
    Hydration,
}

/// `LivestockGene`, in genome order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gene {
    Dung,
    Longevity,
    Yield,
    Fertility,
    Hardiness,
}

/// `ConVar.Livestock` (defaults).
#[derive(Debug, Clone, PartialEq)]
pub struct Convars {
    pub age_scale: f32,
    pub max_per_species: i32,
    pub breed_only_at_home: bool,
    pub grudge_duration: f32,
    pub motherly_duration: f32,
    pub max_trust: f32,
    /// `SenseComponent.maxRefreshIntervalSeconds`.
    pub sense_max_refresh_interval: f32,
    pub trust_to_follow: f32,
    pub trust_to_lead: f32,
    pub curious_break_distance: f32,
    pub curious_chance: f32,
    pub frisky_threshold: f32,
    pub trust_floor: f32,
    pub calmed_trust_floor: f32,
    pub breed_pause_condition: f32,
    pub breed_resume_condition: f32,
    pub condition_full_contentment: f32,
    pub condition_fall_seconds: f32,
    pub condition_rise_seconds: f32,
    pub wild_condition_floor: f32,
    pub dung_condition_floor: f32,
    pub dung_condition_full: f32,
    pub dung_slowest_scale: f32,
    pub inbred_scale: f32,
    pub genes_enabled: bool,
    pub gene_good_chance: f32,
    pub gene_bad_chance: f32,
    pub gene_mutation_chance: f32,
    pub max_litter_size: i32,
    pub gene_dung_bad: f32,
    pub gene_dung_good: f32,
    pub gene_longevity_bad: f32,
    pub gene_longevity_good: f32,
    pub gene_yield_bad: f32,
    pub gene_yield_good: f32,
    pub gene_fertility_bad: f32,
    pub gene_fertility_good: f32,
    pub gene_hardiness_bad: f32,
    pub gene_hardiness_good: f32,
    pub special_chance: f32,
    pub dynastic_names: bool,
    pub dev_name_chance: f32,
    pub namelocale: String,
    pub baseline_name_weight: i32,
    pub locale_names: bool,
    pub familiarity_radius: f32,
    pub familiarity_rate: f32,
    pub defend_reaction_time: f32,
    pub familiarity_hurt_penalty: f32,
    pub familiarity_distress_penalty: f32,
    pub breeding_enabled: bool,
    pub breed_search_radius: f32,
    pub grudge_range: f32,
    pub trust_to_tolerate: f32,
    pub familiarity_forget_scale: f32,
    pub lead_break_distance: f32,
    pub price_condition_floor: f32,
    pub price_condition_full: f32,
    pub price_worst_scale: f32,
    pub price_age_prime: f32,
    pub price_oldest_scale: f32,
    pub price_wild_penalty: f32,
    pub price_gene_weight: f32,
}

impl Default for Convars {
    fn default() -> Self {
        Self {
            familiarity_forget_scale: 3.0,
            lead_break_distance: 7.0,
            price_condition_floor: 0.15,
            price_condition_full: 0.8,
            price_worst_scale: 0.4,
            price_age_prime: 0.5,
            price_oldest_scale: 0.5,
            price_wild_penalty: 0.85,
            price_gene_weight: 1.0,
            breeding_enabled: true,
            breed_search_radius: 30.0,
            grudge_range: 8.0,
            trust_to_tolerate: 30.0,
            age_scale: 1.0,
            max_per_species: 300,
            breed_only_at_home: false,
            grudge_duration: 45.0,
            motherly_duration: 300.0,
            max_trust: 900.0,
            sense_max_refresh_interval: 1.0,
            trust_to_follow: 5.0,
            trust_to_lead: 300.0,
            curious_break_distance: 20.0,
            curious_chance: 0.2,
            frisky_threshold: 0.85,
            trust_floor: 60.0,
            calmed_trust_floor: 60.0,
            breed_pause_condition: 0.6,
            breed_resume_condition: 0.7,
            condition_full_contentment: 0.5,
            condition_fall_seconds: 3600.0,
            condition_rise_seconds: 3600.0,
            wild_condition_floor: 0.5,
            dung_condition_floor: 0.15,
            dung_condition_full: 0.8,
            dung_slowest_scale: 3.0,
            inbred_scale: 0.5,
            genes_enabled: true,
            gene_good_chance: 0.2,
            gene_bad_chance: 0.3,
            gene_mutation_chance: 0.0,
            max_litter_size: 3,
            gene_dung_bad: 0.6,
            gene_dung_good: 1.6,
            gene_longevity_bad: 0.65,
            gene_longevity_good: 1.5,
            gene_yield_bad: 0.6,
            gene_yield_good: 1.6,
            gene_fertility_bad: 0.65,
            gene_fertility_good: 1.6,
            gene_hardiness_bad: 0.7,
            gene_hardiness_good: 1.5,
            special_chance: 0.005,
            dynastic_names: true,
            dev_name_chance: 0.0,
            namelocale: "en".into(),
            baseline_name_weight: 5,
            locale_names: true,
            familiarity_radius: 20.0,
            familiarity_rate: 1.0,
            defend_reaction_time: 5.0,
            familiarity_hurt_penalty: 60.0,
            familiarity_distress_penalty: 30.0,
        }
    }
}

/// The prefab's serialized fields (class defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub starving_threshold: f32,
    pub day_budget_window: f32,
    pub old_age_slow_fraction: f32,
    pub old_age_very_slow_fraction: f32,
    pub old_age_range_factor: f32,
    pub old_age_rest_duration_scale: f32,
    pub lie_down_duration: f32,
    pub bed_down_duration: f32,
    pub raise_head_duration: f32,
    pub calving_lie_down_seconds: f32,
    pub time_to_grow: f32,
    pub grow_time_variance: f32,
    pub form: SexForm,
    /// `DungItem != null`.
    pub has_dung_item: bool,
    pub dung_interval: f32,
    pub dung_interval_variance: f32,
    pub sleep_time_variance: f32,
    pub herd_gather_distance: f32,
    pub consume_threshold: f32,
    pub barrel_water_per_drink: i32,
    pub trough_fullness_per_calorie: f32,
    pub min_standing_water_depth: f32,
    pub max_standing_water_depth: f32,
    pub comfortable_herd_size: i32,
    pub crowded_herd_size: i32,
    pub comfortable_packing: f32,
    pub crowded_packing: f32,
    pub severe_packing: f32,
    pub social_search_radius: f32,
    pub packing_radius: f32,
    pub packing_height: f32,
    pub adult_equivalent: f32,
    pub personal_space_change_rate: f32,
    pub distress_radius: f32,
    pub regroup_search_radius: f32,
    pub calf_threat_distance: f32,
    pub mother_shelter_distance: f32,
    pub fullness_decay_rate: f32,
    pub hydration_decay_rate: f32,
    pub trough_fullness_ceiling: f32,
    pub starting_fullness: f32,
    pub starting_hydration: f32,
    pub stand_up_duration: f32,
    pub wake_up_duration: f32,
    pub consume_search_radius: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            starving_threshold: 0.2,
            day_budget_window: 300.0,
            old_age_slow_fraction: 0.55,
            old_age_very_slow_fraction: 0.8,
            old_age_range_factor: 0.15,
            old_age_rest_duration_scale: 4.0,
            lie_down_duration: 5.2,
            bed_down_duration: 8.2,
            raise_head_duration: 1.7,
            calving_lie_down_seconds: 45.0,
            time_to_grow: 0.0,
            grow_time_variance: 0.1,
            form: SexForm::Either,
            has_dung_item: false,
            dung_interval: 0.0,
            dung_interval_variance: 0.2,
            sleep_time_variance: 45.0,
            herd_gather_distance: 6.0,
            consume_threshold: 0.95,
            barrel_water_per_drink: 200,
            trough_fullness_per_calorie: 0.0021,
            min_standing_water_depth: 0.05,
            max_standing_water_depth: 0.5,
            comfortable_herd_size: 8,
            crowded_herd_size: 12,
            comfortable_packing: 2.0,
            crowded_packing: 5.0,
            severe_packing: 9.0,
            social_search_radius: 20.0,
            packing_radius: 2.5,
            packing_height: 2.0,
            adult_equivalent: 1.0,
            personal_space_change_rate: 0.01,
            distress_radius: 40.0,
            regroup_search_radius: 40.0,
            calf_threat_distance: 6.0,
            mother_shelter_distance: 12.0,
            fullness_decay_rate: 0.001,
            hydration_decay_rate: 1e-5,
            trough_fullness_ceiling: 0.8,
            starting_fullness: 0.8,
            starting_hydration: 1.0,
            stand_up_duration: 3.0,
            wake_up_duration: 6.5,
            consume_search_radius: 25.0,
        }
    }
}
