use bevy_ecs::prelude::World;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{quat, v3};
use rsf_server::deep_sea_portals::PortalStatics;
use rsf_server::emit::live::deep_sea::{ENTRANCE, EXIT, is_inside_portal};

fn unit_box(at: rsf_physics::Vec3, size: f32) -> Obb {
    Obb::new(at, v3(size, size, size), quat(0.0, 0.0, 0.0, 1.0), Bounds { center: v3(0.0, 0.0, 0.0), extents: v3(0.5, 0.5, 0.5) })
}

/// Before any `InitBounds` both statics are `default(OBB)`, which contains the origin alone.
#[test]
fn unset_statics_are_default_obbs() {
    let w = World::new();
    for mode in [ENTRANCE, EXIT] {
        assert!(is_inside_portal(&w, v3(0.0, 0.0, 0.0), mode));
        assert!(!is_inside_portal(&w, v3(0.0, 0.001, 0.0), mode));
    }
}

/// `Entrance` tests the entrance bounds; any other mode the exit's.
#[test]
fn mode_picks_the_bounds() {
    let mut w = World::new();
    w.insert_resource(PortalStatics { entrance_bounds: Some(unit_box(v3(100.0, 0.0, 0.0), 10.0)), exit_bounds: Some(unit_box(v3(-100.0, 0.0, 0.0), 10.0)), ..Default::default() });
    assert!(is_inside_portal(&w, v3(104.0, 4.0, -4.0), ENTRANCE));
    assert!(!is_inside_portal(&w, v3(106.0, 0.0, 0.0), ENTRANCE));
    assert!(!is_inside_portal(&w, v3(104.0, 0.0, 0.0), EXIT));
    assert!(is_inside_portal(&w, v3(-104.0, 0.0, 0.0), EXIT));
    assert!(is_inside_portal(&w, v3(-104.0, 0.0, 0.0), 0), "None reads the exit bounds");
}
