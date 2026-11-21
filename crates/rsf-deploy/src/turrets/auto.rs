//! The `AutoTurret` pieces rsf-server's `autoturret/` doesn't port: auth checks from the trigger,
//! the remote-control identifier, the interference save, PostServerLoad and the cached actions
//! (as the `InvokeHandler` keys rsf-server schedules).

use crate::env::{Env, mark, traced};

pub const SERVER_THINK: &str = "AutoTurret.ServerThink";
pub const SERVER_DO: &str = "AutoTurret.ServerDo";
pub const SEND_AIM_DIR: &str = "AutoTurret.SendAimDir";

/// `ProtoBuf.AutoTurret`'s interference fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InterferenceSave {
    pub power_order: i32,
    pub interference_list: Vec<u64>,
}

pub trait AutoTurretEnv: Env {
    fn send_network_update(&mut self, turret: u64);
    /// `ContainerIOEntity.PostServerLoad` (the base chain).
    fn base_post_server_load(&mut self, turret: u64);
    /// `AutoTurret.Reload()`
    fn reload(&mut self, turret: u64);
    /// `AutoTurret.PostServerLoad_Interference()`
    fn post_server_load_interference(&mut self, turret: u64);
}

/// port: AutoTurret.IsAuthed(BasePlayer) — `authorizedPlayers` holds the user id.
pub fn is_authed(authorized: &[u64], user_id: u64) -> bool {
    authorized.contains(&user_id)
}

/// port: AutoTurret.OnEntityEnterTrigger — an unauthed player marks the auth list dirty;
/// `player` = the entity's user id when it is a BasePlayer.
pub fn on_entity_enter_trigger(authorized: &[u64], auth_dirty: &mut bool, player: Option<u64>) {
    mark("AutoTurret.OnEntityEnterTrigger");
    if let Some(p) = player
        && !is_authed(authorized, p)
    {
        *auth_dirty = true;
    }
}

/// port: AutoTurret.UpdateIdentifier — an id in use elsewhere is refused; the update goes anyway.
pub fn update_identifier(env: &mut dyn AutoTurretEnv, turret: u64, rc_identifier: &mut String, new_id: &str) {
    traced(env, "AutoTurret.UpdateIdentifier", turret, &[], |env| {
        if !crate::cctv::id_in_use(env, new_id) {
            *rc_identifier = new_id.to_owned();
        }
        env.send_network_update(turret);
    })
}

/// port: AutoTurret.Save_Interference — the valid interfering turrets' net ids.
pub fn save_interference(power_order: i32, interfering: &[u64], mut is_valid: impl FnMut(u64) -> bool) -> InterferenceSave {
    mark("AutoTurret.Save_Interference");
    let interference_list = interfering.iter().copied().filter(|&id| is_valid(id)).collect();
    InterferenceSave { power_order, interference_list }
}

/// port: AutoTurret.PostServerLoad — `applies_interference` = `ShouldApplyInterference()`.
pub fn post_server_load(env: &mut dyn AutoTurretEnv, turret: u64, total_ammo_dirty: &mut bool, applies_interference: bool) {
    traced(env, "AutoTurret.PostServerLoad", turret, &[], |env| {
        env.base_post_server_load(turret);
        *total_ammo_dirty = true;
        env.reload(turret);
        if applies_interference {
            env.post_server_load_interference(turret);
        }
    })
}

/// port: AutoTurret.get_actionServerThink
pub fn action_server_think() -> &'static str {
    mark("AutoTurret.get_actionServerThink");
    SERVER_THINK
}

/// port: AutoTurret.get_actionServerDo
pub fn action_server_do() -> &'static str {
    mark("AutoTurret.get_actionServerDo");
    SERVER_DO
}

/// port: AutoTurret.get_actionSendAimDir
pub fn action_send_aim_dir() -> &'static str {
    mark("AutoTurret.get_actionSendAimDir");
    SEND_AIM_DIR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct T {
        in_use: bool,
        calls: Vec<&'static str>,
    }

    impl Env for T {
        fn can_build(&mut self, _: u64) -> bool {
            false
        }
        fn id_in_use(&mut self, _: &str) -> bool {
            self.in_use
        }
    }

    impl AutoTurretEnv for T {
        fn send_network_update(&mut self, _: u64) {
            self.calls.push("update");
        }
        fn base_post_server_load(&mut self, _: u64) {
            self.calls.push("base");
        }
        fn reload(&mut self, _: u64) {
            self.calls.push("reload");
        }
        fn post_server_load_interference(&mut self, _: u64) {
            self.calls.push("interference");
        }
    }

    #[test]
    fn identifier_refused_when_in_use() {
        let mut env = T { in_use: true, ..T::default() };
        let mut id = "A".to_owned();
        update_identifier(&mut env, 1, &mut id, "B");
        assert_eq!((id.as_str(), env.calls.as_slice()), ("A", ["update"].as_slice()));
        env.in_use = false;
        update_identifier(&mut env, 1, &mut id, "B");
        assert_eq!(id, "B");
    }

    #[test]
    fn enter_marks_unauthed_only() {
        let mut dirty = false;
        on_entity_enter_trigger(&[5], &mut dirty, Some(5));
        on_entity_enter_trigger(&[5], &mut dirty, None);
        assert!(!dirty);
        on_entity_enter_trigger(&[5], &mut dirty, Some(6));
        assert!(dirty);
    }

    #[test]
    fn interference_save_and_load() {
        let mut env = T::default();
        assert_eq!(save_interference(4, &[2, 3, 4], |id| id != 3), InterferenceSave { power_order: 4, interference_list: vec![2, 4] });
        let mut dirty = false;
        post_server_load(&mut env, 1, &mut dirty, true);
        assert!(dirty);
        assert_eq!(env.calls, ["base", "reload", "interference"]);
    }
}
