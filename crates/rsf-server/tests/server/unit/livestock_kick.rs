use rsf_server::livestock::kick::*;

#[test]
fn gen2_json_gives_shoves_and_tracking_blows_by_state_name() {
    let j = r#"{"prefabs":[{"prefabID":7,"fsm":{
        "kickBehind":{"_Name":"KickBehind","Damage":15.0,"DamageType":"Blunt","Delay":0.5,"hitRange":3.5,"hitAngle":180.0},
        "headbutt":{"_Name":"Headbutt","damage":35.0,"DamageType":"Blunt","damageDelay":0.7,"radius":2.5},
        "narrow":{"_Name":"Narrow","Damage":1.0,"DamageType":"Blunt","Delay":0.5,"hitRange":2.0,"hitAngle":60.0},
        "graze":{"_Name":"Graze"}}}]}"#;
    let b = blows(j);
    assert_eq!(b.len(), 2, "a narrow shove (no facing test ported) and a non-attack state are left out");
    assert_eq!(b.get(&(7, "KickBehind".into())), Some(&Blow { damage: 15.0, damage_type: 11, delay: 0.5, reach: Reach::Shove { hit_range: 3.5 } }));
    assert_eq!(b.get(&(7, "Headbutt".into())), Some(&Blow { damage: 35.0, damage_type: 11, delay: 0.7, reach: Reach::Tracking { radius: 2.5 } }));
}
