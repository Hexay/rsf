//! `ConVar.Livestock`'s live values as rsf-ai's [`Convars`]: each `livestock.<name>` the console
//! holds, else the C# initialiser (`Convars::default`).

use std::cell::RefCell;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::livestock::Convars;
use rsf_ai::livestock::overgrazing::GrazeConvars;

use crate::conn::convars::{ConsoleVars, flag, float, int};

thread_local! {
    /// The last values parsed here and their [`ConsoleVars::stamp`].
    static PARSED: RefCell<(Option<u64>, Arc<Convars>)> = RefCell::new((None, Arc::default()));
}

/// The values as of now; parsed again only after a console set.
pub fn of(world: &World) -> Arc<Convars> {
    let Some(stamp) = world.get_resource::<ConsoleVars>().map(ConsoleVars::stamp) else { return Arc::default() };
    PARSED.with_borrow_mut(|(at, c)| {
        if *at != Some(stamp) {
            (*at, *c) = (Some(stamp), Arc::new(parse(world)));
        }
        c.clone()
    })
}

/// The overgrazing part (`OvergrazedArea.RegisterGraze`).
pub fn graze(world: &World) -> GrazeConvars {
    let d = GrazeConvars::default();
    GrazeConvars {
        enabled: flag(world, "livestock.overgrazingenabled", d.enabled),
        radius: float(world, "livestock.overgrazedarearadius", d.radius),
        cooldown_minutes: float(world, "livestock.overgrazedareacooldownminutes", d.cooldown_minutes),
        grazes_until_overgrazed: int(world, "livestock.grazesuntilovergrazed", d.grazes_until_overgrazed),
        debug: flag(world, "livestock.debugovergrazing", d.debug),
    }
}

fn parse(world: &World) -> Convars {
    let mut c = Convars::default();
    for (name, slot) in [
        ("agescale", &mut c.age_scale),
        ("grudgeduration", &mut c.grudge_duration),
        ("motherlyduration", &mut c.motherly_duration),
        ("maxtrust", &mut c.max_trust),
        ("trusttofollow", &mut c.trust_to_follow),
        ("trusttolead", &mut c.trust_to_lead),
        ("curiousbreakdistance", &mut c.curious_break_distance),
        ("curiouschance", &mut c.curious_chance),
        ("friskythreshold", &mut c.frisky_threshold),
        ("trustfloor", &mut c.trust_floor),
        ("calmedtrustfloor", &mut c.calmed_trust_floor),
        ("breedpausecondition", &mut c.breed_pause_condition),
        ("breedresumecondition", &mut c.breed_resume_condition),
        ("conditionfullcontentment", &mut c.condition_full_contentment),
        ("conditionfallseconds", &mut c.condition_fall_seconds),
        ("conditionriseseconds", &mut c.condition_rise_seconds),
        ("wildconditionfloor", &mut c.wild_condition_floor),
        ("dungconditionfloor", &mut c.dung_condition_floor),
        ("dungconditionfull", &mut c.dung_condition_full),
        ("dungslowestscale", &mut c.dung_slowest_scale),
        ("inbredscale", &mut c.inbred_scale),
        ("genegoodchance", &mut c.gene_good_chance),
        ("genebadchance", &mut c.gene_bad_chance),
        ("genemutationchance", &mut c.gene_mutation_chance),
        ("genedungbad", &mut c.gene_dung_bad),
        ("genedunggood", &mut c.gene_dung_good),
        ("genelongevitybad", &mut c.gene_longevity_bad),
        ("genelongevitygood", &mut c.gene_longevity_good),
        ("geneyieldbad", &mut c.gene_yield_bad),
        ("geneyieldgood", &mut c.gene_yield_good),
        ("genefertilitybad", &mut c.gene_fertility_bad),
        ("genefertilitygood", &mut c.gene_fertility_good),
        ("genehardinessbad", &mut c.gene_hardiness_bad),
        ("genehardinessgood", &mut c.gene_hardiness_good),
        ("specialchance", &mut c.special_chance),
        ("devnamechance", &mut c.dev_name_chance),
        ("familiarityradius", &mut c.familiarity_radius),
        ("familiarityrate", &mut c.familiarity_rate),
        ("familiarityforgetscale", &mut c.familiarity_forget_scale),
        ("defendreactiontime", &mut c.defend_reaction_time),
        ("familiarityhurtpenalty", &mut c.familiarity_hurt_penalty),
        ("familiaritydistresspenalty", &mut c.familiarity_distress_penalty),
        ("breedsearchradius", &mut c.breed_search_radius),
        ("grudgerange", &mut c.grudge_range),
        ("trusttotolerate", &mut c.trust_to_tolerate),
        ("leadbreakdistance", &mut c.lead_break_distance),
        ("priceconditionfloor", &mut c.price_condition_floor),
        ("priceconditionfull", &mut c.price_condition_full),
        ("priceworstscale", &mut c.price_worst_scale),
        ("priceageprime", &mut c.price_age_prime),
        ("priceoldestscale", &mut c.price_oldest_scale),
        ("pricewildpenalty", &mut c.price_wild_penalty),
        ("pricegeneweight", &mut c.price_gene_weight),
    ] {
        *slot = float(world, &format!("livestock.{name}"), *slot);
    }
    for (name, slot) in [
        ("breedonlyathome", &mut c.breed_only_at_home),
        ("genesenabled", &mut c.genes_enabled),
        ("dynasticnames", &mut c.dynastic_names),
        ("localenames", &mut c.locale_names),
        ("breedingenabled", &mut c.breeding_enabled),
    ] {
        *slot = flag(world, &format!("livestock.{name}"), *slot);
    }
    for (name, slot) in [
        ("maxperspecies", &mut c.max_per_species),
        ("maxlittersize", &mut c.max_litter_size),
        ("baselinenameweight", &mut c.baseline_name_weight),
    ] {
        *slot = int(world, &format!("livestock.{name}"), *slot);
    }
    if let Some(s) = world.get_resource::<ConsoleVars>().and_then(|v| v.get("livestock.namelocale")) {
        c.namelocale = s.to_string();
    }
    c
}
