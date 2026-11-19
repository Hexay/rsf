//! Hook subscription bitset: a hook site checks `subscribed(Hook::X)` (one load + branch) before
//! crossing into .NET. The managed side reports 0 ↔ ≥1 subscriber transitions by hook name.

use std::sync::atomic::{AtomicU64, Ordering};

macro_rules! hooks {
    ($($name:ident),* $(,)?) => {
        /// Hooks with a Rust-side site. Oxide names; order is the bit index.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u32)]
        pub enum Hook { $($name),* }

        impl Hook {
            pub const ALL: &[Hook] = &[$(Hook::$name),*];

            pub fn name(self) -> &'static str {
                match self { $(Hook::$name => stringify!($name)),* }
            }

            pub fn from_name(name: &str) -> Option<Hook> {
                match name { $(stringify!($name) => Some(Hook::$name),)* _ => None }
            }
        }
    };
}

hooks! {
    OnServerInitialized,
    OnServerSave,
    OnServerShutdown,
    OnNewSave,
    OnPlayerConnected,
    OnPlayerDisconnected,
    OnPlayerChat,
    OnServerCommand,
    OnEntitySpawned,
    OnEntityKill,
    OnEntityTakeDamage,
    OnEntityDeath,
    OnPlayerSleep,
    OnPlayerSleepEnded,
    OnPlayerRespawned,
    CanLootEntity,
    OnLootEntity,
    OnLootEntityEnd,
    OnCollectiblePickup,
    OnDispenserGather,
    OnDispenserBonus,
    CanBuild,
    OnEntityBuilt,
    OnDispenserGathered,
    OnDispenserBonusReceived,
    OnCollectiblePickedup,
    OnPlayerHealthChange,
    OnPlayerDeath,
    CanLootPlayer,
    CanMountEntity,
    OnEntityMounted,
    CanDismountEntity,
    OnEntityDismounted,
    OnOvenToggle,
    OnStructureUpgrade,
    OnPlayerAttack,
    OnHammerHit,
    OnExplosiveThrown,
    OnExplosiveDropped,
    OnTurretTarget,
    CanMoveItem,
    OnCupboardAuthorize,
    OnCupboardAssign,
    OnCupboardDeauthorize,
    OnCupboardClearList,
    OnTeamCreate,
    OnTeamCreated,
    OnTeamLeave,
    OnTeamAcceptInvite,
    OnTeamRejectInvite,
    OnTeamKick,
    OnTeamMemberInvite,
    OnTeamMemberPromote,
    OnTeamDisband,
    OnTeamDisbanded,
    CanPickupEntity,
    OnPlayerLootEnd,
    OnPlayerInput,
    OnPlayerVoice,
    OnLootSpawn,
    CanUseLockedEntity,
    OnItemAction,
    OnItemCraft,
    OnItemCraftFinished,
    CanCraft,
    OnItemDeployed,
    OnGrowableGather,
    OnPlayerRespawn,
    OnStructureRepair,
    OnPlayerViolation,
    OnItemUse,
    OnFuelConsume,
    CanAcceptItem,
    OnItemAddedToContainer,
    OnItemRemovedFromContainer,
    OnActiveItemChanged,
    OnGrowableGathered,
    CanBeWounded,
    OnPlayerWound,
    OnPlayerRecover,
    OnItemPickup,
    OnStructureDemolish,
    OnEntityGroundMissing,
    OnSupplyDropLanded,
    CanHackCrate,
    OnCrateHack,
    OnCodeEntered,
    OnLootPlayer,
    OnSwitchToggle,
    OnSwitchToggled,
    OnStructureRotate,
    OnDoorOpened,
    OnTurretAuthorize,
    CanPickupLock,
    OnServerUserSet,
    OnServerUserRemove,
    OnTick,
    OnItemDropped,
    OnRunPlayerMetabolism,
    OnRocketLaunched,
    OnDoorClosed,
    CanUpdateSign,
    OnSignUpdated,
    CanAdministerVending,
    OnRotateVendingMachine,
    OnVendingShopOpened,
    OnBuyVendingItem,
    CanHideStash,
    OnSpinWheel,
    OnVehiclePush,
    CanAssignBed,
    CanChangeCode,
    OnPlayerRevive,
    OnPlayerRecovered,
    OnHealingItemUse,
    OnItemResearch,
    CanChangeGrade,
    CanAffordUpgrade,
    CanDropActiveItem,
    OnPlayerDropActiveItem,
    OnItemCraftCancelled,
    OnMeleeAttack,
    OnFireBallDamage,
    OnCargoPlaneSignaled,
    OnSupplyDropDropped,
    OnAirdrop,
    OnCargoShipEgress,
    CanHelicopterTarget,
    CanHelicopterStrafeTarget,
    CanBradleyApcTarget,
    CanBeTargeted,
    CanUseVending,
    OnServerMessage,
    OnClientCommand,
    OnCargoShipHarborApproach,
    OnCargoShipHarborArrived,
    OnCargoShipHarborLeave,
    OnMeleeThrown,
    CanCombineDroppedItem,
    OnFireBallSpread,
    OnFlameThrowerBurn,
    OnLootNetworkUpdate,
    OnHelicopterTarget,
    OnQuarryGather,
    OnVendingTransaction,
    OnExplosiveDud,
    OnMlrsFire,
    OnMlrsFired,
    OnTerrainInitialized,
    OnTrapTrigger,
    OnWeaponReload,
    OnTurretStartup,
    OnTurretShutdown,
    OnPayForPlacement,
    CanLock,
    CanUnlock,
    OnCodeChanged,
    OnDoorKnocked,
    OnStashHidden,
    OnButtonPress,
    OnMixingTableToggle,
    OnHotAirBalloonToggle,
    OnCrateHackEnd,
    OnMlrsFiringEnded,
    CanRenameBed,
    OnVendingShopRename,
    OnToggleVendingBroadcast,
    CanHelicopterStrafe,
    CanHelicopterUseNapalm,
    OnPlayerSleepEnd,
    OnPlayerKicked,
    OnRconCommand,
    OnRconMessage,
    CanMannequinSwap,
    CanMannequinChangePose,
    OnMagazineReload,
    OnSprayCreate,
    OnBookmarkControlStarted,
    OnBookmarkControl,
    OnBookmarkControlEnd,
    OnBookmarkControlEnded,
    OnCounterTargetChange,
    OnCounterModeToggle,
    CanDeployItem,
    OnEntityMarkHostile,
    OnCrateDropped,
    OnEntityDistanceCheck,
    OnEntityVisibilityCheck,
    OnEntityFromOwnerCheck,
    OnEngineStart,
    OnEngineStarted,
    OnEngineStartFinished,
    OnEngineStop,
    OnEngineStopped,
    CanWearItem,
    CanEquipItem,
    CanStackItem,
    OnLoseCondition,
    OnTurretDeauthorize,
    OnTurretClearList,
    OnTurretModeToggle,
    OnQuarryToggle,
    OnPlayerCorpseSpawned,
    OnCardSwipe,
    OnElevatorMove,
    OnElevatorButtonPress,
    OnPlayerLand,
    OnWeaponFired,
    OnPlayerDrink,
    OnCorpsePopulate,
    OnPlayerTick,
    OnFindBurnable,
    OnHelicopterDropCrate,
    OnCrateSpawned,
    OnPatrolHelicopterTakeDamage,
    CanResearchItem,
    OnEventTrigger,
    CanNetworkTo,
    OnItemSplit,
    OnMaxStackable,
    OnEntityEnter,
    OnSurveyGather,
    OnBradleyApcInitialize,
    OnContainerDropItems,
    OnInventoryNetworkUpdate,
    CanPurchaseItem,
    OnInputUpdate,
    OnExcavatorSuppliesRequest,
    OnExcavatorSuppliesRequested,
    OnTurretToggle,
    OnEntitySaved,
    OnPlayerColliderEnable,
    OnEntityLeave,
    CanAffordToPlace,
    OnClientAuth,
    OnNpcTarget,
    OnPlayerSetInfo,
    OnServerInformationUpdated,
}

const WORDS: usize = 4;
const _: () = assert!(Hook::ALL.len() <= WORDS * 64);

static SUBSCRIBED: [AtomicU64; WORDS] = [const { AtomicU64::new(0) }; WORDS];

#[inline]
pub fn subscribed(hook: Hook) -> bool {
    let i = hook as usize;
    SUBSCRIBED[i / 64].load(Ordering::Relaxed) & (1 << (i % 64)) != 0
}

pub fn set_subscribed(hook: Hook, on: bool) {
    let i = hook as usize;
    let bit = 1u64 << (i % 64);
    if on {
        SUBSCRIBED[i / 64].fetch_or(bit, Ordering::Relaxed);
    } else {
        SUBSCRIBED[i / 64].fetch_and(!bit, Ordering::Relaxed);
    }
}

pub fn clear_all() {
    for w in &SUBSCRIBED {
        w.store(0, Ordering::Relaxed);
    }
}

/// Every subscribed hook, for logs and tests.
pub fn subscribed_hooks() -> Vec<Hook> {
    Hook::ALL.iter().copied().filter(|&h| subscribed(h)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_bits_toggle() {
        for &h in Hook::ALL {
            assert_eq!(Hook::from_name(h.name()), Some(h));
        }
        assert!(!subscribed(Hook::OnEntityDeath));
        set_subscribed(Hook::OnEntityDeath, true);
        assert!(subscribed(Hook::OnEntityDeath));
        assert!(!subscribed(Hook::OnEntityKill));
        set_subscribed(Hook::OnEntityDeath, false);
        assert!(!subscribed(Hook::OnEntityDeath));
    }
}
