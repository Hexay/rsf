//! `SpawnGroup`'s instance list and spawn/retire counters (SpawnGroup.cs:68-72, 231-241).
//! Breadth pass: unwired (ours keeps `Live::spawned` without the counters).

/// `SpawnGroup.spawnInstances` with `ObjectsAdded`/`ObjectsRemoved`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpawnInstances<T> {
    pub instances: Vec<T>,
    objects_added: i32,
    objects_removed: i32,
}

impl<T: PartialEq> SpawnInstances<T> {
    /// port: SpawnGroup.get_ObjectsAdded
    #[crate::probe::hit]
    pub fn get_objects_added(&self) -> i32 {
        self.objects_added
    }

    /// port: SpawnGroup.set_ObjectsAdded
    #[crate::probe::hit]
    pub fn set_objects_added(&mut self, v: i32) {
        self.objects_added = v;
    }

    /// port: SpawnGroup.get_ObjectsRemoved
    #[crate::probe::hit]
    pub fn get_objects_removed(&self) -> i32 {
        self.objects_removed
    }

    /// port: SpawnGroup.set_ObjectsRemoved
    #[crate::probe::hit]
    pub fn set_objects_removed(&mut self, v: i32) {
        self.objects_removed = v;
    }

    /// port: SpawnGroup.get_ObjectsActive
    #[crate::probe::hit]
    pub fn get_objects_active(&self) -> i32 {
        self.instances.len() as i32
    }

    /// port: SpawnGroup.ObjectSpawned
    #[crate::probe::hit]
    pub fn object_spawned(&mut self, instance: T) {
        self.instances.push(instance);
        self.objects_added = self.objects_added.wrapping_add(1);
    }

    /// port: SpawnGroup.ObjectRetired — `List.Remove`: the first equal instance, if any.
    #[crate::probe::hit]
    pub fn object_retired(&mut self, instance: &T) {
        if let Some(i) = self.instances.iter().position(|x| x == instance) {
            self.instances.remove(i);
        }
        self.objects_removed = self.objects_removed.wrapping_add(1);
    }
}
