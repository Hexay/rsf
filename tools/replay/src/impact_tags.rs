//! Tags `EffectDictionary.LookupEffect` draws with the entity hit (`draws::Rec::tag`, read by rsf_server
//! `combat::effects::impact_effect`), so a victim ours lacks (an NPC no client saw) leaves its calls unused.

use capdiff::names::Names;
use rsf_net::tap::Record;
use rsf_net::{Direction, Packet};

use crate::draws::Rec;

const SITE: &str = "EffectDictionary.LookupEffect";
/// The dictionary's folders for a hit.
const FOLDERS: [&str; 2] = ["assets/bundled/prefabs/fx/decals/", "assets/bundled/prefabs/fx/impacts/"];
/// How long a drawn effect may take to reach the tap's write thread; a draw older than this had none (an illegal placement).
const SENT_WITHIN: f64 = 0.1;

/// Each impact effect vanilla sent: its time and the entity it is on (0: the world).
fn impacts(recs: &[Record], names: &Names) -> Vec<(f64, u64)> {
    let mut out: Vec<(f64, u64)> = recs
        .iter()
        .filter(|r| r.dir == "out" && r.ty == "Effect")
        .filter_map(|r| match Packet::decode(Direction::ServerToClient, &r.raw) {
            Ok(Packet::Effect(e)) => {
                let name = names.get(e.0.pooledstringid);
                FOLDERS.iter().any(|f| name.starts_with(f)).then_some((r.t, e.0.entity.0))
            }
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Each effect takes the first open draw before it: both are in vanilla's call order. An effect a client sent
/// has no draw.
fn assign(draws: &mut [Rec], impacts: &[(f64, u64)]) {
    let mut open = draws.iter_mut().filter(|r| r.site == SITE).peekable();
    for &(t, ent) in impacts {
        while open.next_if(|r| r.t < t - SENT_WITHIN).is_some() {}
        if let Some(r) = open.next_if(|r| r.t <= t) {
            r.tag = ent;
        }
    }
}

pub fn tag(draws: &mut [Rec], recs: &[Record], names: &Names) {
    if draws.iter().any(|r| r.site == SITE) {
        assign(draws, &impacts(recs, names));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(site: &str, t: f64) -> Rec {
        Rec { t, site: site.into(), depth: 0, s0: [1; 4], s1: [2; 4], ent: None, tag: 0 }
    }

    #[test]
    fn a_draw_belongs_to_the_entity_its_effect_is_on() {
        let mut d = [draw(SITE, 1.0), draw(SITE, 1.001), draw("Other.Site", 1.002), draw(SITE, 2.0), draw(SITE, 5.0), draw(SITE, 5.001), draw(SITE, 6.0)];
        // 0.5 and 5.5: effects without a draw; the draw at 2.0 sent none; both hits at 5 were drawn before either was sent
        assign(&mut d, &[(0.5, 9), (1.003, 7), (1.003, 7), (5.002, 8), (5.002, 0), (5.5, 9), (6.0, 6)]);
        assert_eq!(d.map(|r| r.tag), [7, 7, 0, 0, 8, 0, 6]);
    }
}
