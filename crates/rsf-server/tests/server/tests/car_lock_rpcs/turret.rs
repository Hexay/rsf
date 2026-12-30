//! `MountedWeapon.SV_ReceiveClientAim`: the gunner's own client turns the turret, the others see it.

use rsf_physics::{Collider, Geom, v3};
use rsf_proto::{Limits, Message as _};
use rsf_proto::generated::protobuf::ServersideMountedWeaponSnapshot;

use super::*;
use crate::physics::Physics;

const AIM: &str = "MountedWeapon.SV_ReceiveClientAim";

struct Gun {
    c: Car,
    turret: Entity,
    seat: Entity,
}

impl Gun {
    /// A turret with its seat beside the player.
    fn new() -> Self {
        let mut c = Car::locked();
        let w = c.world();
        let mut spawn = |prefab: u32| {
            let e = crate::entity::spawn::spawn_prefab(w, prefab, Vec3::new(5.0, 1.0, 5.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
            crate::lifecycle::server_init(w, e);
            e
        };
        let (turret, seat) = (spawn(TURRET), spawn(TURRET_SEAT));
        let owner = w.get::<Networkable>(turret).unwrap().id.0;
        let geom = Geom::Sphere { center: v3(5.0, 1.5, 5.0), radius: 0.2 };
        w.resource::<Physics>().world.add_dynamic(Collider { geom, layer: 13, owner, px: None });
        c.h.advance(Duration::from_secs(2));
        Self { c, turret, seat }
    }

    fn sit(&mut self) {
        let (me, seat) = (self.c.me, self.seat);
        crate::vehicle::mount::mount_player(self.c.world(), me, seat, NEAR);
        assert!(mounted_on(self.c.world(), seat) == Some(me));
    }

    /// The turret angles (yaw, pitch, force) sent out after the client's aim.
    fn aim(&mut self, yaw: f32, pitch: f32) -> Vec<(f32, f32, bool)> {
        let entity = self.c.world().get::<Networkable>(self.turret).unwrap().id.0;
        let args = ServersideMountedWeaponSnapshot { time: 0.0, pitch, yaw, force: false }.to_bytes().unwrap();
        let m = RpcMessage { entity, name_id: rpc_id(AIM), args };
        let mut out = self.c.h.send(1, m.encode().unwrap());
        out.extend(self.c.h.advance(Duration::from_millis(200)));
        let sent = packets(&out, 1).into_iter().filter_map(|p| match p {
            Packet::SyncVar(s) if s.entity == entity => ServersideMountedWeaponSnapshot::decode(&s.value, Limits::rpc()).ok(),
            _ => None,
        });
        sent.map(|s| (s.yaw, s.pitch, s.force)).collect()
    }

    fn antihack(&mut self, level: &str) {
        crate::tests::vehicle_decay_effects::convar(&mut self.c.h, "mountedweapon.antihack_level", level);
    }
}

#[test]
fn the_gunner_turns_the_turret() {
    let mut g = Gun::new();
    assert_eq!(g.aim(30.0, -5.0), [], "nobody in the seat");
    g.sit();
    assert_eq!(g.aim(30.0, -5.0), [(30.0, -5.0, false)]);
    assert_eq!(g.aim(170.0, -5.0), [(170.0, -5.0, false)], "antihack_level 0 checks nothing");
}

#[test]
fn the_antihack_levels_hold_the_turret() {
    let mut g = Gun::new();
    g.sit();
    g.antihack("1");
    let held = g.aim(170.0, 0.0);
    assert_eq!(held.len(), 1);
    assert!((held[0].0 - 50.0).abs() < 1e-3 && held[0].2, "clamped to the seat's yaw: {held:?}");
    g.antihack("2");
    assert_eq!(g.aim(20.0, 0.0), [(20.0, 0.0, false)]);
    assert_eq!(g.aim(-20.0, 0.0), [(20.0, 0.0, true)], "a 40 degree snap");
}
