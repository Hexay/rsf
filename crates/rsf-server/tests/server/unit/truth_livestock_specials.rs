use rsf_ai::livestock::genome::Allele;
use rsf_ai::livestock::specials::ForcedGene;
use rsf_ai::livestock::{Gene, SexForm};
use rsf_server::truth::livestock_specials::*;

#[test]
fn parses_an_entry_and_an_absent_table() {
    let text = r#"{"present": true, "table": {"Entries": [{"AllowBadGenes": false, "Genes": [{"First": "Good", "Gene": "Yield", "Second": "Ok"}],
        "Name": "Melk", "Sex": "Female", "Species": ["LivestockSpecies:Cow.Species"], "Weight": 2.0}, null]}}"#;
    let t = from_json(text).unwrap().unwrap();
    let e = t.entries.as_ref().unwrap();
    let s = e[0].as_ref().unwrap();
    assert_eq!((s.name.as_deref(), s.sex, s.weight), (Some("Melk"), SexForm::Female, 2.0));
    assert_eq!(s.species, Some(vec![Some(species_handle("LivestockSpecies:Cow.Species"))]));
    assert_eq!(s.genes, Some(vec![Some(ForcedGene { gene: Gene::Yield, first: Allele::Good, second: Allele::Ok })]));
    assert!(e[1].is_none());
    assert_eq!(from_json(r#"{"present": false}"#).unwrap(), None);
}
