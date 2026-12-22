//! A simulated car's or bike's spin for the watch, read off its PhysX actor (nothing off the scene).
//! Gotcha: `rigidBody.position`/`.rotation`/`Px*` (car_body_vector) read `Car::body`, whose pose is rebuilt from the
//! actor's each step: ulps off the actor's own.

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "rigidBody.angularVelocity",
        read: |w, e| crate::item_physics::physx::cars::state(w, e).map(|s| crate::probe::V::Floats(s.w.to_vec())),
        set: None,
    }
}
