//! Who the movement checks skip: admins and developers using admin cheats (noclip flying),
//! spectators and invisible players.

use crate::config::Config;
use crate::state::AntiHackState;

/// The player facts `AntiHack.ShouldIgnore` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Subject {
    /// `BasePlayer.IsFlying`: `modelState.flying` (the client's admin noclip).
    pub flying: bool,
    /// `PlayerFlags.IsAdmin` (connection auth level ≥ 1).
    pub admin: bool,
    /// `PlayerFlags.IsDeveloper`.
    pub developer: bool,
    /// `PlayerFlags.Spectating`.
    pub spectating: bool,
    /// `BasePlayer.isInvisible`.
    pub invisible: bool,
}

/// `BasePlayer.UsedAdminCheat`'s default window.
const ADMIN_CHEAT_SECONDS: f32 = 2.0;

impl AntiHackState {
    /// port: AntiHack.ShouldIgnore — stamps `LastAdminCheatTime` while flying, and once for an
    /// admin or developer that has none, so a fresh admin is ignored for its first 2 s.
    pub fn should_ignore(&mut self, cfg: &Config, who: &Subject, now: f32) -> bool {
        let p = &mut self.player;
        if who.flying {
            p.last_admin_cheat_time = now;
        } else if (who.admin || who.developer) && p.last_admin_cheat_time == 0.0 {
            p.last_admin_cheat_time = now;
        }
        let cheat = cfg.admincheat && self.used_admin_cheat(now, ADMIN_CHEAT_SECONDS);
        if who.admin && (cfg.userlevel < 1 || cheat) {
            return true;
        }
        if who.developer && (cfg.userlevel < 2 || cheat) {
            return true;
        }
        who.spectating || who.invisible
    }

    /// port: BasePlayer.UsedAdminCheat
    pub fn used_admin_cheat(&self, now: f32, seconds: f32) -> bool {
        now - self.player.last_admin_cheat_time < seconds
    }
}

#[cfg(test)]
mod tests {
    use rsf_physics::Vec3;

    use super::*;

    fn state() -> AntiHackState {
        AntiHackState::new(Vec3::ZERO)
    }

    #[test]
    fn a_flying_admin_is_ignored_until_two_seconds_after_landing() {
        let (cfg, mut ah) = (Config::default(), state());
        let flying = Subject {
            flying: true,
            admin: true,
            ..Subject::default()
        };
        let walking = Subject {
            flying: false,
            ..flying
        };
        assert!(ah.should_ignore(&cfg, &flying, 10.0));
        assert!(ah.should_ignore(&cfg, &walking, 11.9));
        assert!(!ah.should_ignore(&cfg, &walking, 12.0));
    }

    #[test]
    fn a_fresh_admin_gets_a_grace_window_and_a_player_never_does() {
        let (cfg, mut ah) = (Config::default(), state());
        let admin = Subject {
            admin: true,
            ..Subject::default()
        };
        assert!(ah.should_ignore(&cfg, &admin, 50.0));
        assert!(!ah.should_ignore(&cfg, &admin, 52.5));
        let flying_player = Subject {
            flying: true,
            ..Subject::default()
        };
        assert!(!state().should_ignore(&cfg, &flying_player, 50.0));
    }

    #[test]
    fn userlevel_zero_ignores_admins_and_spectators_are_always_ignored() {
        let cfg = Config {
            userlevel: 0,
            ..Config::default()
        };
        let mut ah = state();
        let admin = Subject {
            admin: true,
            ..Subject::default()
        };
        ah.should_ignore(&cfg, &admin, 1.0);
        assert!(ah.should_ignore(&cfg, &admin, 100.0));
        let spectator = Subject {
            spectating: true,
            ..Subject::default()
        };
        assert!(state().should_ignore(&Config::default(), &spectator, 100.0));
    }
}
