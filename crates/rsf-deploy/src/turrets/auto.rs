//! The `AutoTurret` pieces rsf-server's `autoturret/` doesn't port: auth checks from the trigger,
//! the remote-control identifier, the interference save, PostServerLoad and the cached actions.

use crate::env::{Env, traced};

/// The auto turret fields these ports read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AutoTurret {
    pub id: u64,
    /// `authorizedPlayers` (user ids).
    pub authorized: Vec<u64>,
    pub auth_dirty: bool,
    pub rc_identifier: String,
    /// `PowerOrder`
    pub power_order: i32,
    /// `interferringTurrets` (net ids, set order).
    pub interfering: Vec<u64>,
    pub total_ammo_dirty: bool,
    /// `ShouldApplyInterference()` (false on NPC turrets).
    pub applies_interference: bool,
}

/// `ProtoBuf.AutoTurret`'s interference fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InterferenceSave {
    pub power_order: i32,
    pub interference_list: Vec<u64>,
}

pub trait AutoTurretEnv: Env {
    /// `BaseNetworkable.IsValid()` of entity `id`.
    fn is_valid(&mut self, id: u64) -> bool;
    fn send_network_update(&mut self, turret: u64);
    /// `ContainerIOEntity.PostServerLoad` (the base chain).
    fn base_post_server_load(&mut self, turret: u64);
    /// `AutoTurret.Reload()`
    fn reload(&mut self, turret: u64);
    /// `AutoTurret.PostServerLoad_Interference()`
    fn post_server_load_interference(&mut self, turret: u64);
}

/// port: AutoTurret.IsAuthed(BasePlayer)
pub fn is_authed(t: &AutoTurret, user_id: u64) -> bool {
    t.authorized.contains(&user_id)
}

/// port: AutoTurret.OnEntityEnterTrigger — an unauthed player marks the auth list dirty;
/// `player` = the entity's user id when it is a BasePlayer.
pub fn on_entity_enter_trigger(t: &mut AutoTurret, player: Option<u64>) {
    if let Some(p) = player
        && !is_authed(t, p)
    {
        t.auth_dirty = true;
    }
}

/// port: AutoTurret.UpdateIdentifier — an id in use elsewhere is refused; the update goes anyway.
pub fn update_identifier(env: &mut dyn AutoTurretEnv, t: &mut AutoTurret, new_id: &str) {
    traced(env, "AutoTurret.UpdateIdentifier", t.id, &[], |env| {
        if !env.id_in_use(new_id) {
            t.rc_identifier = new_id.to_owned();
        }
        env.send_network_update(t.id);
    })
}

/// port: AutoTurret.Save_Interference — the valid interfering turrets' net ids.
pub fn save_interference(env: &mut dyn AutoTurretEnv, t: &AutoTurret) -> InterferenceSave {
    let interference_list = t.interfering.iter().copied().filter(|&id| env.is_valid(id)).collect();
    InterferenceSave { power_order: t.power_order, interference_list }
}

/// port: AutoTurret.PostServerLoad
pub fn post_server_load(env: &mut dyn AutoTurretEnv, t: &mut AutoTurret) {
    traced(env, "AutoTurret.PostServerLoad", t.id, &[], |env| {
        env.base_post_server_load(t.id);
        t.total_ammo_dirty = true;
        env.reload(t.id);
        if t.applies_interference {
            env.post_server_load_interference(t.id);
        }
    })
}

/// port: AutoTurret.get_actionServerThink
pub const fn action_server_think() -> &'static str {
    "ServerThink"
}

/// port: AutoTurret.get_actionServerDo
pub const fn action_server_do() -> &'static str {
    "ServerDo"
}

/// port: AutoTurret.get_actionSendAimDir
pub const fn action_send_aim_dir() -> &'static str {
    "SendAimDir"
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
        fn is_valid(&mut self, id: u64) -> bool {
            id != 3
        }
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
        let mut t = AutoTurret { rc_identifier: "A".into(), ..AutoTurret::default() };
        update_identifier(&mut env, &mut t, "B");
        assert_eq!((t.rc_identifier.as_str(), env.calls.as_slice()), ("A", ["update"].as_slice()));
        env.in_use = false;
        update_identifier(&mut env, &mut t, "B");
        assert_eq!(t.rc_identifier, "B");
    }

    #[test]
    fn enter_marks_unauthed_only() {
        let mut t = AutoTurret { authorized: vec![5], ..AutoTurret::default() };
        on_entity_enter_trigger(&mut t, Some(5));
        on_entity_enter_trigger(&mut t, None);
        assert!(!t.auth_dirty);
        on_entity_enter_trigger(&mut t, Some(6));
        assert!(t.auth_dirty);
    }

    #[test]
    fn interference_save_and_load() {
        let mut env = T::default();
        let mut t = AutoTurret { power_order: 4, interfering: vec![2, 3, 4], applies_interference: true, ..AutoTurret::default() };
        assert_eq!(save_interference(&mut env, &t), InterferenceSave { power_order: 4, interference_list: vec![2, 4] });
        post_server_load(&mut env, &mut t);
        assert!(t.total_ammo_dirty);
        assert_eq!(env.calls, ["base", "reload", "interference"]);
    }
}
