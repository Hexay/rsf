//! An oven leaving the world or changing parent: the cook queue and the sprinkler grid.

use super::{Oven, OvenEnv, traced};

/// port: BaseOven.DoServerDestroy
pub fn do_server_destroy(env: &mut dyn OvenEnv, o: &mut Oven) {
    crate::env::traced(env, "BaseOven.DoServerDestroy", o.id, &[], |env| {
        env.base_do_server_destroy(o);
        o.queued = false;
        env.splashable_deregister(o);
    })
}

/// port: BaseOven.OnParentChanging
pub fn on_parent_changing(env: &mut dyn OvenEnv, o: &Oven, old_parent: Option<u64>, new_parent: Option<u64>) {
    traced(env, "BaseOven.OnParentChanging", o, &[], |env| {
        env.base_on_parent_changing(o, old_parent, new_parent);
        env.splashable_on_parent_changed(o, old_parent, new_parent);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::Env;
    use crate::ovens::{ItemInfo, OvenItem};

    #[derive(Default)]
    struct Log(Vec<&'static str>);

    impl Env for Log {
        fn can_build(&mut self, _: u64) -> bool {
            false
        }
    }

    impl OvenEnv for Log {
        fn item_info(&mut self, _: i32) -> Option<ItemInfo> {
            None
        }
        fn is_material_output(&mut self, _: f32, _: i32) -> bool {
            false
        }
        fn create_item(&mut self, _: i32, _: i32) -> OvenItem {
            OvenItem::default()
        }
        fn drop_item(&mut self, _: &Oven, _: OvenItem) {}
        fn random_value(&mut self) -> f32 {
            0.0
        }
        fn random_range(&mut self, a: f32, _: f32) -> f32 {
            a
        }
        fn now(&mut self) -> f32 {
            0.0
        }
        fn is_powered(&mut self, _: u64) -> bool {
            false
        }
        fn base_do_server_destroy(&mut self, o: &Oven) {
            assert!(o.queued, "base runs before the queue removal");
            self.0.push("base");
        }
        fn splashable_deregister(&mut self, _: &Oven) {
            self.0.push("deregister");
        }
        fn base_on_parent_changing(&mut self, _: &Oven, _: Option<u64>, _: Option<u64>) {
            self.0.push("base_parent");
        }
        fn splashable_on_parent_changed(&mut self, _: &Oven, _: Option<u64>, _: Option<u64>) {
            self.0.push("splash_parent");
        }
    }

    #[test]
    fn destroy_leaves_queue_after_base() {
        let mut env = Log::default();
        let mut o = Oven { queued: true, ..Oven::default() };
        do_server_destroy(&mut env, &mut o);
        assert!(!o.queued);
        assert_eq!(env.0, ["base", "deregister"]);
    }

    #[test]
    fn parent_change_base_then_grid() {
        let mut env = Log::default();
        on_parent_changing(&mut env, &Oven::default(), Some(1), None);
        assert_eq!(env.0, ["base_parent", "splash_parent"]);
    }
}
