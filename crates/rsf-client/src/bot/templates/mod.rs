//! Multi-step flows the random loop cannot stumble into: each is a short script over
//! [`Bot`](super::agent::Bot) steps, with a readiness check on the state model and the board.

mod base;
mod fight;
mod social;

pub use fight::nearest_hittable;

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
}

pub const ALL: [Template; 10] = [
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
        }
    }

    pub fn by_name(s: &str) -> Option<Self> {
        ALL.into_iter().find(|t| t.name() == s)
    }

    /// The surface keys it exercises: its coverage weight.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Self::BoxLoot => &["Planner.DoPlace", "StorageContainer.RPC_OpenLoot", "PlayerInventory.MoveItem", "inventory.endloot"],
            Self::LockBox => &["Deployer.DoDeploy", "CodeLock.RPC_ChangeCode", "CodeLock.TryLock"],
            Self::TryLock => &["CodeLock.UnlockWithCode", "StorageContainer.RPC_OpenLoot"],
            Self::Craft => &["craft.add"],
            Self::Melee => &["BaseMelee.PlayerAttack"],
            Self::Shoot => &["BaseProjectile.CLProject", "BasePlayer.OnProjectileAttack", "BaseProjectile.StartReload", "BaseProjectile.Reload"],
            Self::Duel => &["BaseMelee.PlayerAttack", "BasePlayer.RPC_Assist", "MedicalTool.UseOther"],
            Self::Sleep => &[],
            Self::LootSleeper => &["BasePlayer.RPC_LootPlayer"],
            Self::DeployPickup => &["Planner.DoPlace", "BaseCombatEntity.RPC_PickupStart"],
        }
    }

    /// Whether the state and the board allow it now.
    pub fn ready(self, sh: &Shared, v: &View, me: usize) -> bool {
        let board = sh.board_of(me).borrow();
        let others_awake = v.other_players().any(|p| p.player.is_some_and(|(_, f)| f & 0x10 == 0));
        let can_place = board.no_place_until.is_none_or(|t| t <= std::time::Instant::now());
        match self {
            Self::TryLock => board.locks.iter().any(|l| l.owner != me),
            Self::LootSleeper => board.sleepers.iter().any(|s| s.bot != me),
            // One sleeper at a time, never the group's first bot, and someone must stay to loot it.
            Self::Sleep => sh.member(me) != 0 && sh.cfg.bots > 1 && board.sleepers.is_empty(),
            Self::Duel => others_awake && !board.hold.contains_key(&me),
            Self::BoxLoot | Self::LockBox | Self::DeployPickup => can_place,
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
            Self::Melee => fight::melee(bot).await,
            Self::Shoot => fight::shoot(bot).await,
            Self::Duel => social::duel_revive(bot).await,
            Self::Sleep => social::sleep(bot).await,
            Self::LootSleeper => social::loot_sleeper(bot).await,
        }
    }
}
