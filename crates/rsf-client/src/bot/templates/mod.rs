//! Multi-step flows the random loop cannot stumble into: each is a short script over
//! [`Bot`](super::agent::Bot) steps, with a readiness check on the state model and the board.

mod base;
pub mod fight;
pub(super) mod siege;
mod social;

pub use fight::{Aim, nearest_hittable, swing_at_point};

/// Logs a template that could not go on, and ends it.
fn skipped(bot: &Bot, template: &str, why: &str) -> Result<()> {
    let o = super::observe::Outcome::failed(why);
    bot.note("template", template, serde_json::json!(why), &o);
    Ok(())
}

use super::agent::Bot;
use super::shared::Shared;
use super::view::View;
use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    /// Place a box, open it, move an item in and back out, close.
    BoxLoot,
    /// Place a box, deploy a code lock on it, set a code, lock it (posted to the board).
    LockBox,
    /// Another bot's locked box: a wrong code, the right code, open it.
    TryLock,
    Craft,
    /// Swing a hatchet at a player or a box.
    Melee,
    /// Fire the revolver at a target, report the hit, reload.
    Shoot,
    /// Spear another bot until wounded, then revive it.
    Duel,
    /// Disconnect (leaving a sleeper) and come back later.
    Sleep,
    /// Loot another bot's sleeper.
    LootSleeper,
    /// Place a box and pick it up with the hammer.
    DeployPickup,
    /// Deploy a ballista or mortar: mount, aim, reload, fire.
    Siege,
    /// Mutated surface input (`bot/mutate`); only its own scenario runs it, never a random pick.
    Mutate,
    /// Shoot the nearest big animal dead (repro scripts only).
    Hunt,
}

pub const ALL: [Template; 11] = [
    Template::BoxLoot,
    Template::LockBox,
    Template::TryLock,
    Template::Craft,
    Template::Melee,
    Template::Shoot,
    Template::Duel,
    Template::Sleep,
    Template::LootSleeper,
    Template::DeployPickup,
    Template::Siege,
];

impl Template {
    pub fn name(self) -> &'static str {
        match self {
            Self::BoxLoot => "box_loot",
            Self::LockBox => "lock_box",
            Self::TryLock => "try_lock",
            Self::Craft => "craft",
            Self::Melee => "melee",
            Self::Shoot => "shoot",
            Self::Duel => "duel_revive",
            Self::Sleep => "sleep",
            Self::LootSleeper => "loot_sleeper",
            Self::DeployPickup => "deploy_pickup",
            Self::Siege => "siege",
            Self::Mutate => "mutate",
            Self::Hunt => "hunt",
        }
    }

    pub fn by_name(s: &str) -> Option<Self> {
        ALL.into_iter().chain([Self::Mutate, Self::Hunt]).find(|t| t.name() == s)
    }

    /// The surface keys it exercises: its coverage weight.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Self::BoxLoot => &["Planner.DoPlace", "StorageContainer.RPC_OpenLoot", "PlayerInventory.MoveItem", "inventory.endloot"],
            Self::LockBox => &["Deployer.DoDeploy", "CodeLock.RPC_ChangeCode", "CodeLock.TryLock"],
            Self::TryLock => &["CodeLock.UnlockWithCode", "StorageContainer.RPC_OpenLoot"],
            Self::Craft => &["craft.add"],
            Self::Melee => &["BaseMelee.PlayerAttack"],
            Self::Shoot | Self::Hunt => &["BaseProjectile.CLProject", "BasePlayer.OnProjectileAttack", "BaseProjectile.StartReload", "BaseProjectile.Reload"],
            Self::Duel => &["BaseMelee.PlayerAttack", "BasePlayer.RPC_Assist", "MedicalTool.UseOther"],
            Self::Sleep | Self::Mutate => &[],
            Self::LootSleeper => &["BasePlayer.RPC_LootPlayer"],
            Self::DeployPickup => &["Planner.DoPlace", "BaseCombatEntity.RPC_PickupStart"],
            Self::Siege => &[
                "BaseMountable.RPC_WantsMount",
                "BallistaGun.SERVER_SwitchAmmoTo",
                "BallistaGun.SERVER_ReloadStart",
                "BallistaGun.SERVER_CancelReload",
                "BallistaGun.SERVER_FireClientProjectile",
            ],
        }
    }

    /// Whether the state and the board allow it now.
    pub fn ready(self, sh: &Shared, v: &View, me: usize) -> bool {
        let board = sh.board_of(me).borrow();
        // A group mate standing: awake (not Sleeping 0x10) and not Wounded (0x40).
        let others_awake = v
            .other_players()
            .any(|p| p.player.is_some_and(|(u, f)| f & 0x50 == 0 && board.userids.values().any(|b| *b == u)));
        match self {
            Self::TryLock => board.locks.iter().any(|l| l.owner != me),
            Self::LootSleeper => board.sleepers.iter().any(|s| s.bot != me),
            // One sleeper at a time, never the group's first bot, and someone must stay to loot it.
            Self::Sleep => sh.member(me) != 0 && sh.cfg.bots > 1 && board.sleepers.is_empty(),
            Self::Duel => others_awake && !board.hold.contains_key(&me),
            _ => true,
        }
    }

    pub async fn run(self, bot: &mut Bot) -> Result<()> {
        match self {
            Self::BoxLoot => base::box_loot(bot).await,
            Self::LockBox => base::lock_box(bot).await,
            Self::TryLock => base::try_lock(bot).await,
            Self::Craft => base::craft(bot).await,
            Self::DeployPickup => base::deploy_pickup(bot).await,
            Self::Siege => siege::siege(bot).await,
            Self::Melee => fight::melee(bot).await,
            Self::Shoot => fight::shoot(bot).await,
            Self::Duel => social::duel_revive(bot).await,
            Self::Sleep => social::sleep(bot).await,
            Self::LootSleeper => social::loot_sleeper(bot).await,
            Self::Mutate => super::mutate::run(bot).await,
            Self::Hunt => fight::hunt(bot).await,
        }
    }
}
