//! `Effect.server.CanPlayImpactEffect`: a hit under a lake's surface plays its impact only on flesh or water.

use std::sync::Arc;

use rsf_physics::{Collider, Geom, Obb, Quat, Vec3 as PVec3, v3};

use super::damage_fixture::Fight;
use crate::combat::effects::impact_effect;
use crate::combat::hit::HitInfo;
use crate::physics::Physics;
use crate::truth::{EffectDictionary, StringPool};
use crate::world::{HeightMap, WorldInfo};

const FX: &str = "assets/bundled/prefabs/fx/impacts/test.prefab";
const WOOD: u32 = 11;
const WATER: u32 = 12;
const FLESH: u32 = 13;

struct Lake {
    f: Fight,
    /// On the surface, 5 m above the bed.
    surface: PVec3,
}

impl Lake {
    /// `lab`: a `WaterVisibilityTrigger` around the lake's middle.
    fn new(lab: bool) -> Self {
        let mut f = Fight::new();
        let surface: PVec3 = f.b_pos.into();
        let flat = |y: f32| HeightMap::new(1000, 2, vec![((y + 500.0) / 1000.0 * 32767.0).round() as i16; 4]).unwrap();
        let w = f.h.sim.world_mut();
        let mut layers = super::spawn::layers(2, |_, _| 0);
        layers.water = Some(flat(surface.y));
        w.insert_resource(layers);
        w.resource_mut::<WorldInfo>().height = flat(surface.y - 5.0);
        let names = [("wood", WOOD), ("water", WATER), ("flesh", FLESH), (FX, 14)];
        w.insert_resource(StringPool::new(names.iter().map(|&(n, id)| (n.to_owned(), id)).collect()));
        for (material, _) in &names[..3] {
            w.resource_mut::<EffectDictionary>().0.insert(format!("assets/bundled/prefabs/fx/impacts/blunt/{material}"), vec![FX.into()]);
        }
        let mut phys = Physics::empty();
        if lab {
            let geom = Geom::Box(Obb { center: surface, rotation: Quat::IDENTITY, half: v3(3.0, 3.0, 3.0) });
            let volume = Collider { geom, layer: rsf_physics::layers::layer::TRIGGER, px: None, owner: 0 };
            Arc::get_mut(&mut phys.world).unwrap().set_water_ignores(vec![volume]);
        }
        w.insert_resource(phys);
        Self { f, surface }
    }

    /// Whether a hit `up` from the surface plays its impact for a viewer beside it.
    fn plays(&mut self, material: u32, up: f32) -> bool {
        let info = HitInfo { hit_position_world: self.surface + v3(0.0, up, 0.0), hit_normal_world: PVec3::UP, hit_material: material, ..Default::default() };
        assert!(info.do_hit_effects);
        impact_effect(self.f.h.sim.world_mut(), &info, None);
        let out = self.f.h.advance(std::time::Duration::from_millis(1));
        super::harness::packets(&out, 1).iter().any(|p| matches!(p, rsf_net::Packet::Effect(e) if e.0.pooledstringid == 14))
    }
}

#[test]
fn a_hit_under_water_plays_no_impact_but_on_flesh_or_water() {
    let mut l = Lake::new(false);
    assert!(l.plays(WOOD, 0.5), "above the surface");
    assert!(!l.plays(WOOD, -0.5), "under it");
    assert!(l.plays(FLESH, -0.5));
    assert!(l.plays(WATER, -0.5));
    assert!(!l.plays(WOOD, -5.5), "in the bed");
    assert!(l.plays(WOOD, -6.5), "over 1 m under the terrain is no water");
}

#[test]
fn a_hit_in_a_lab_under_water_plays_its_impact() {
    let mut l = Lake::new(true);
    assert!(l.plays(WOOD, -0.5));
    assert!(!l.plays(WOOD, -4.0), "outside the lab");
}
