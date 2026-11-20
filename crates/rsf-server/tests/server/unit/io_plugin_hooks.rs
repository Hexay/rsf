use bevy_ecs::prelude::*;
use rsf_io::graph::Io;

use rsf_server::entity::NetIndex;
use rsf_server::io::plugin_hooks::*;

#[derive(Resource)]
struct Mark(u32);

fn world() -> World {
    let mut w = World::new();
    w.init_resource::<NetIndex>();
    w.insert_resource(Mark(7));
    w
}

#[test]
fn lent_world_comes_back() {
    let mut w = world();
    let id = w.id();
    let mut io = Io::default();
    let fired = lent(&mut w, &mut io, |io, mut env| {
        assert_eq!(env.get().resource::<Mark>().0, 7);
        let fired = io.hooks.as_mut().expect("lent").on_input_update(1, 5, 0);
        env.get().resource_mut::<Mark>().0 = 8;
        fired
    });
    assert!(!fired && io.hooks.is_none());
    assert_eq!((w.id(), w.resource::<Mark>().0), (id, 8));
    let again = lent(&mut w, &mut io, |_, mut env| env.get().id());
    assert_eq!(again, id, "a reused spare never stands in for the world");
}

#[test]
#[should_panic(expected = "locked twice")]
fn hook_inside_env_borrow_panics() {
    let mut w = world();
    lent(&mut w, &mut Io::default(), |io, mut env| {
        let _held = env.get();
        io.hooks.as_mut().expect("lent").on_turret_toggle(1);
    });
}
