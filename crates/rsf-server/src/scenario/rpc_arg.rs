//! An `rsf.call` RPC argument `<player>[|s:<string>|i:<int>|u:<uint>|f:<float>|b:<bool>]`
//! (tools/tap ScenarioRpcBody.cs): the sending player and the body in NetWrite's layout
//! (little-endian; a string is a u32 byte count + UTF-8).

use bevy_ecs::prelude::*;

/// `(player, body)`; `None` for an unknown tag or field.
pub fn parse(world: &World, token: &str) -> Option<(Entity, Vec<u8>)> {
    let mut parts = token.split('|');
    let player = super::find(world, parts.next()?)?;
    let mut body = Vec::new();
    for f in parts {
        let (kind, v) = f.split_once(':')?;
        match kind {
            "s" => {
                body.extend((v.len() as u32).to_le_bytes());
                body.extend(v.as_bytes());
            }
            "i" => body.extend(v.parse::<i32>().ok()?.to_le_bytes()),
            "u" => body.extend(v.parse::<u32>().ok()?.to_le_bytes()),
            "f" => body.extend(v.parse::<f32>().ok()?.to_le_bytes()),
            "b" => body.push(u8::from(v == "1" || v.eq_ignore_ascii_case("true"))),
            _ => return None,
        }
    }
    Some((player, body))
}
