use rsf_server::truth::livestock_species::*;
use rsf_server::truth::livestock_specials::species_handle;

#[test]
fn a_species_names_its_adults_by_sex() -> Result<(), String> {
    let text = r#"{"LivestockSpecies:Cow.Species": {"AdultFemale": "assets/rust.ai/agents/cow/cow.prefab",
        "AdultMale": "assets/rust.ai/agents/bull/bull.prefab", "ChildFemale": "x"},
        "LivestockSpecies:Sheep.Species": {"AdultFemale": "", "SaleValueScale": 0.6}}"#;
    let all = from_json(text)?;
    let cow = &all[&species_handle("LivestockSpecies:Cow.Species")];
    assert_eq!(cow.adult_for(false), Some("assets/rust.ai/agents/cow/cow.prefab"));
    assert_eq!(cow.adult_for(true), Some("assets/rust.ai/agents/bull/bull.prefab"));
    assert_eq!(cow.sale_value_scale, 1.0, "the field's default");
    let sheep = &all[&species_handle("LivestockSpecies:Sheep.Species")];
    assert_eq!((sheep.adult_for(false), sheep.sale_value_scale), (None, 0.6));
    Ok(())
}
