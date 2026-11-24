//! `livestockspecials.json` (truth `livestockspecials`): `LivestockSpecialTable.Instance`, the
//! named animals a population spawn can turn up as. Onto [`super::prefabs::Prefabs`].

use rsf_ai::livestock::genome::Allele;
use rsf_ai::livestock::specials::{ForcedGene, Special, SpecialTable};
use rsf_ai::livestock::{Gene, SexForm, Species};
use serde_json::Value;

use crate::Error;

pub const FILE: &str = "livestockspecials.json";

/// The host's handle for a `LivestockSpecies` asset ref (`"LivestockSpecies:Cow.Species"`): FNV-1a.
pub fn species_handle(asset_ref: &str) -> Species {
    asset_ref.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn allele(v: &Value) -> Option<Allele> {
    Some(match v.as_str()? {
        "Bad" => Allele::Bad,
        "Ok" => Allele::Ok,
        "Good" => Allele::Good,
        _ => return None,
    })
}

fn gene(v: &Value) -> Option<Gene> {
    Some(match v.as_str()? {
        "Dung" => Gene::Dung,
        "Longevity" => Gene::Longevity,
        "Yield" => Gene::Yield,
        "Fertility" => Gene::Fertility,
        "Hardiness" => Gene::Hardiness,
        _ => return None,
    })
}

pub fn sex_form(v: Option<&Value>) -> SexForm {
    match v.and_then(Value::as_str) {
        Some("Female") => SexForm::Female,
        Some("Male") => SexForm::Male,
        _ => SexForm::Either,
    }
}

fn forced(v: &Value) -> Option<ForcedGene> {
    Some(ForcedGene { gene: gene(v.get("Gene")?)?, first: allele(v.get("First")?)?, second: allele(v.get("Second")?)? })
}

fn special(v: &Value) -> Special {
    let list = |k: &str| v.get(k).and_then(Value::as_array);
    Special {
        name: v.get("Name").and_then(Value::as_str).map(str::to_owned),
        species: list("Species").map(|a| a.iter().map(|s| s.as_str().map(species_handle)).collect()),
        sex: sex_form(v.get("Sex")),
        genes: list("Genes").map(|a| a.iter().map(forced).collect()),
        allow_bad_genes: v.get("AllowBadGenes").and_then(Value::as_bool).unwrap_or(false),
        weight: v.get("Weight").and_then(Value::as_f64).map_or(1.0, |w| w as f32),
    }
}

/// `None` = the asset didn't load (`"present": false`).
pub fn from_json(text: &str) -> Result<Option<SpecialTable>, Error> {
    let root: Value = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
    if root.get("present").and_then(Value::as_bool) != Some(true) {
        return Ok(None);
    }
    let entries = root.pointer("/table/Entries").and_then(Value::as_array).map(|a| a.iter().map(|e| (!e.is_null()).then(|| special(e))).collect());
    Ok(Some(SpecialTable { entries }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_an_entry_and_an_absent_table() -> Result<(), Error> {
        let text = r#"{"present": true, "table": {"Entries": [{"AllowBadGenes": false, "Genes": [{"First": "Good", "Gene": "Yield", "Second": "Ok"}],
            "Name": "Melk", "Sex": "Female", "Species": ["LivestockSpecies:Cow.Species"], "Weight": 2.0}, null]}}"#;
        let t = from_json(text)?.ok_or("no table")?;
        let e = t.entries.as_ref().ok_or("no entries")?;
        let s = e[0].as_ref().ok_or("entry 0 null")?;
        assert_eq!((s.name.as_deref(), s.sex, s.weight), (Some("Melk"), SexForm::Female, 2.0));
        assert_eq!(s.species, Some(vec![Some(species_handle("LivestockSpecies:Cow.Species"))]));
        assert_eq!(s.genes, Some(vec![Some(ForcedGene { gene: Gene::Yield, first: Allele::Good, second: Allele::Ok })]));
        assert!(e[1].is_none());
        assert_eq!(from_json(r#"{"present": false}"#)?, None);
        Ok(())
    }
}
