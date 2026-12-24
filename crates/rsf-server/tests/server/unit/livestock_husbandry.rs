use rsf_server::livestock::husbandry::*;

#[test]
fn a_wild_calf_reports_vanillas_yield_and_sale_value() {
    let v = serde_json::json!({"Age": "Infant", "TimeToGrow": 3600.0, "DungInterval": 600.0, "MilkDef": "item:milk", "MilkAmount": 1, "MilkCooldown": 300.0});
    let f = crate::truth::livestock::parse(&v, &["Cow".into(), "LivestockAnimal".into()]).unwrap();
    let cv = rsf_ai::livestock::Convars::default();
    let a = Animal { f: &f, genes: 0x041A_D659, condition: 1.0, age_left: None, bred: false, species_sale: 1.0, cv: &cv };
    let y = a.yield_now().unwrap();
    assert_eq!((y.amount, y.interval, y.best_of_breed), (1, 300.0, 0.3125));
    assert_eq!(a.dung(), None, "a calf has no DungItem");
    assert_eq!(a.sale_value().to_bits(), 0x3e21_47ac, "hunt-10 s7 calfmale 33309");
    let half = Animal { species_sale: 0.5, ..a };
    assert_eq!(half.sale_value(), 0.5 * f32::from_bits(0x3e21_47ac), "the species scale is the first factor");
    let t = thresholds(&rsf_ai::livestock::Convars::default());
    assert_eq!((tier_for(0.2, &t), tier_for(30.0, &t), tier_for(900.0, &t)), (0, 2, 4));
    assert_eq!(progress_in_tier(165.0, &t), 0.5);
}
