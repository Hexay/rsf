use rsf_server::watch::pinned::*;
use bevy_ecs::prelude::World;
use rsf_server::probe::V;

#[test]
fn names_each_pin_family_on_the_entity() {
    let mut w = World::new();
    let (own, pinned) = (w.spawn_empty().id(), w.spawn(crate::vehicle::track_pins::UpdatePins::default()).id());
    assert!(families(&w, own).is_empty());
    assert_eq!(families(&w, pinned), ["updates"]);
    let f = crate::probe::inventory::iter::<rsf_server::watch::Field>().find(|f| f.path == "rsf.pinned").expect("registered");
    assert!(matches!((f.read)(&w, pinned), Some(V::Str(s)) if s == "updates"));
}
