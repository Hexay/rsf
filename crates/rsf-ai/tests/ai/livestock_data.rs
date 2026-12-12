//! data/ai/livestock-26139947.jsonl carries `ai-gen2-fill`'s truth fields: the team in
//! `life::facts::at_tick`'s shape (what the server's `LsPrefab` reads) and RootMotionData in-place clips.

use rsf_ai::life::facts::at_tick;
use rsf_ai::life::record::{Rec, f32_hex};
use rsf_ai::senses::Stance;
use serde_json::Value;

fn record(class: &str) -> Result<Rec, String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/livestock-26139947.jsonl")).map_err(|e| e.to_string())?;
    let line = text
        .lines()
        .find(|l| serde_json::from_str::<Value>(l).ok().is_some_and(|j| j.get("class").and_then(Value::as_str) == Some(class)))
        .ok_or(format!("no {class} record"))?;
    Rec::parse(line).ok_or(format!("{class}: bad record"))
}

#[test]
fn livestock_team_and_root_motion() -> Result<(), String> {
    let cow = record("Cow")?;
    let team = at_tick(&cow, false).team.ok_or("cow team")?;
    assert_eq!((team.name.as_str(), team.players, team.attackers), ("NPCTeam_Livestock", Stance::Attack, Stance::Attack));
    assert_eq!(team.attacks, ["NPCTeam_Bear", "NPCTeam_Wolf", "NPCTeam_BigCat", "NPCTeam_Crocodile"]);
    assert!(team.fears.is_empty());
    let len = cow.pre.get("hurt.StandKnockdown.inPlaceAnimation.length").and_then(f32_hex).ok_or("cow knockdown length")?;
    assert_eq!(len.to_bits(), 0x403b_bbbc);
    let sheep = record("Sheep")?;
    assert_eq!(at_tick(&sheep, false).team.map(|t| t.name), Some("NPCTeam_Livestock".to_owned()));
    assert!(!sheep.pre.contains_key("hurt.StandKnockdown.name"));
    Ok(())
}
