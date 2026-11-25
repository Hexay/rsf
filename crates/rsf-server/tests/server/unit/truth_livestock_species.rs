use rsf_server::truth::livestock_species::*;
use rsf_server::truth::livestock_specials::species_handle;

#[test]
fn a_species_names_its_adults_by_sex() -> Result<(), String> {
    let text = r#"{"LivestockSpecies:Cow.Species": {"AdultFemale": "assets/rust.ai/agents/cow/cow.prefab",
        "AdultMale": "assets/rust.ai/agents/bull/bull.prefab", "ChildFemale": "x"}}"#;
    let all = from_json(text)?;
    let cow = &all[&species_handle("LivestockSpecies:Cow.Species")];
    assert_eq!(cow.adult_for(false), Some("assets/rust.ai/agents/cow/cow.prefab"));
    assert_eq!(cow.adult_for(true), Some("assets/rust.ai/agents/bull/bull.prefab"));
    Ok(())
}
