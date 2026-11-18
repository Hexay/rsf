//! Harmony routing (docs/server/PLUGINS.md § Harmony routing): vanilla methods we port whose
//! stand-in a plugin patched. A port checks `patched(Site::X)` (one load + branch) and, when set,
//! calls the patched stand-in method through the host (`PluginHost::routed`), so prefixes and
//! postfixes run; the stand-in's body hands its arguments back through the `original` callback,
//! which runs our port then, or queues it (`Effects::calls`) when a plugin called the method itself.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::abi::{RouteAbi, arg, guarded};
use crate::outbox::push;
use crate::world::read_view;

/// How a site's stand-in body (`original`) runs our port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// In its routed call at once; a plugin's own call is queued.
    Call,
    /// At once, also for a plugin's own call: its result (`Route::ret`) is the answer.
    Query,
    /// The port's arguments are local data: in its routed call the caller's body closure runs
    /// (`WorldView::own_body`, `ret` = 1); a plugin's own call is queued and rebuilt from the slots.
    Gate,
}

macro_rules! sites {
    ($($name:ident = $key:literal $kind:ident),* $(,)?) => {
        /// Ported methods Harmony patches can reach. The key is RsfHost/Routing.cs's
        /// `Type.Method(ParamType,…)` (CLR type names).
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u32)]
        pub enum Site { $($name),* }

        impl Site {
            pub const ALL: &[Site] = &[$(Site::$name),*];

            pub fn key(self) -> &'static str {
                match self { $(Site::$name => $key),* }
            }

            pub fn from_key(key: &str) -> Option<Site> {
                match key { $($key => Some(Site::$name),)* _ => None }
            }

            pub fn kind(self) -> Kind {
                match self { $(Site::$name => Kind::$kind),* }
            }
        }
    };
}

sites! {
    BasePlayerTeleport = "BasePlayer.Teleport(Vector3)" Call,
    BaseEntitySignalBroadcast = "BaseEntity.SignalBroadcast(Signal,String,Connection,String,Single)" Call,
    EffectNetworkSend = "EffectNetwork.Send(Effect,EntityNetworkRange)" Gate,
    ItemSetItemOwnership = "Item.SetItemOwnership(BasePlayer,Phrase)" Gate,
    BasePlayerCanBeLooted = "BasePlayer.CanBeLooted(BasePlayer)" Query,
    ItemCrafterGetScaledDuration = "ItemCrafter.GetScaledDuration(ItemBlueprint,Single,Boolean)" Query,
    CollectibleEntityDoPickup = "CollectibleEntity.DoPickup(BasePlayer,Boolean)" Call,
    ResourceDispenserGiveResourceFromItem = "ResourceDispenser.GiveResourceFromItem(BasePlayer,ItemAmount,Single,Single,AttackEntity)" Gate,
    ResourceDispenserAssignFinishBonus = "ResourceDispenser.AssignFinishBonus(BasePlayer,Single,AttackEntity)" Gate,
    ChatSayImpl = "Chat.sayImpl(ChatChannel,Arg)" Gate,
    ChatBroadcast = "Chat.Broadcast(String,String,String,UInt64)" Call,
    BasePlayerPlayerInit = "BasePlayer.PlayerInit(Connection)" Gate,
    SaveRestoreDoAutomatedSave = "SaveRestore.DoAutomatedSave(Boolean)" Gate,
    SaveRestoreLoad = "SaveRestore.Load(String,Boolean)" Query,
    ServerMgrOpenConnection = "ServerMgr.OpenConnection(Boolean)" Query,
    BaseCombatEntityDie = "BaseCombatEntity.Die(HitInfo)" Gate,
    BasePlayerOnDisconnected = "BasePlayer.OnDisconnected()" Gate,
    BasePlayerShouldDropActiveItem = "BasePlayer.ShouldDropActiveItem()" Query,
    ChatSay = "Chat.say(Arg)" Gate,
    ChatBroadcastPlayerAction = "Chat.BroadcastPlayerAction(BasePlayer,String)" Call,
    ChatBroadcastPlayerAction2 = "Chat.BroadcastPlayerAction(BasePlayer,String,BasePlayer,String)" Call,
    BaseMountableMountPlayer = "BaseMountable.MountPlayer(BasePlayer)" Gate,
    BaseOvenSVSwitch = "BaseOven.SVSwitch(RPCMessage)" Gate,
    GrowableEntityPickFruit = "GrowableEntity.RPC_PickFruit(RPCMessage)" Gate,
    GrowableEntityTakeClone = "GrowableEntity.RPC_TakeClone(RPCMessage)" Gate,
    GrowableEntityRemoveDying = "GrowableEntity.RPC_RemoveDying(RPCMessage)" Gate,
    // The *All RPCs: AutoPlant-style prefixes call them; our code runs their port unrouted.
    GrowableEntityPickFruitAll = "GrowableEntity.RPC_PickFruitAll(RPCMessage)" Call,
    GrowableEntityTakeCloneAll = "GrowableEntity.RPC_TakeCloneAll(RPCMessage)" Call,
    GrowableEntityRemoveDyingAll = "GrowableEntity.RPC_RemoveDyingAll(RPCMessage)" Call,
    BootstrapStartupShared = "Bootstrap.StartupShared()" Query,
    // Plugin calls (Standin/Impl/Calls.cs): our code does not route them.
    BaseEntitySetParent = "BaseEntity.SetParent(BaseEntity,UInt32,Boolean,Boolean)" Call,
    BaseCombatEntityHurt = "BaseCombatEntity.Hurt(Single,DamageType,BaseEntity,Boolean)" Call,
    BasePlayerEndLooting = "BasePlayer.EndLooting()" Call,
    PlayerLootClear = "PlayerLoot.Clear()" Call,
    BasePlayerEnsureDismounted = "BasePlayer.EnsureDismounted()" Call,
    BasePlayerDie = "BasePlayer.Die(HitInfo)" Call,
    BaseMountableDismountPlayer = "BaseMountable.DismountPlayer(BasePlayer,Boolean)" Call,
    BaseOvenStartCooking = "BaseOven.StartCooking()" Call,
    BaseOvenStopCooking = "BaseOven.StopCooking()" Call,
    BaseNetworkableKill = "BaseNetworkable.Kill(DestroyMode,Boolean)" Call,
    BaseNetworkableLimitNetworking = "BaseNetworkable.set_limitNetworking(Boolean)" Call,
    // At once: the plugin reads the filled inventory right after (RsfHost resyncs it).
    LootContainerSpawnLoot = "LootContainer.SpawnLoot()" Query,
    LootContainerPopulateLoot = "LootContainer.PopulateLoot()" Query,
    BasePlayerCanBuild = "BasePlayer.CanBuild()" Query,
    CowMilkedAmount = "Cow.MilkedAmount()" Query,
    CowTryMilk = "Cow.TryMilk(BasePlayer)" Gate,
    BaseOvenCanRunWithNoFuel = "BaseOven.get_CanRunWithNoFuel()" Query,
}

const _: () = assert!(Site::ALL.len() <= 64);

static PATCHED: AtomicU64 = AtomicU64::new(0);

#[inline]
pub fn patched(site: Site) -> bool {
    PATCHED.load(Ordering::Relaxed) & (1 << site as u32) != 0
}

pub fn set_patched(site: Site, on: bool) {
    let bit = 1u64 << site as u32;
    if on {
        PATCHED.fetch_or(bit, Ordering::Relaxed);
    } else {
        PATCHED.fetch_and(!bit, Ordering::Relaxed);
    }
}

pub fn clear_all() {
    PATCHED.store(0, Ordering::Relaxed);
}

/// One call's arguments (which slot holds what: `Site` users in rsf-server plugins/route.rs and
/// RsfHost/Routing.cs). Entities by net id; connections by user id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    /// 0 for a static method.
    pub ent: u64,
    pub other: u64,
    pub vec: [f32; 3],
    pub vec2: [f32; 3],
    pub f: [f32; 2],
    pub i: [i64; 2],
    pub s: [String; 3],
    /// See `RouteAbi::ret`.
    pub ret: f64,
}

impl Route {
    /// Runs `f` on the ABI view of this call; `ret` takes the value it left.
    pub(crate) fn abi<R>(&mut self, site: Site, f: impl FnOnce(&mut RouteAbi) -> R) -> R {
        use crate::abi::Str;
        let (out, ret) = {
            let mut a = RouteAbi {
                site: Str::of(site.key()),
                ent: self.ent,
                other: self.other,
                vec: self.vec,
                vec2: self.vec2,
                f: self.f,
                i: self.i,
                s: [Str::of(&self.s[0]), Str::of(&self.s[1]), Str::of(&self.s[2])],
                ret: self.ret,
            };
            let out = f(&mut a);
            (out, a.ret)
        };
        self.ret = ret;
        out
    }

    fn of(a: &RouteAbi) -> Route {
        Route {
            ent: a.ent,
            other: a.other,
            vec: a.vec,
            vec2: a.vec2,
            f: a.f,
            i: a.i,
            s: [arg(a.s[0]), arg(a.s[1]), arg(a.s[2])],
            ret: a.ret,
        }
    }
}

thread_local! {
    /// The routed call in flight: its stand-in body runs our port at once (`original`).
    static ROUTING: Cell<Option<(Site, u64)>> = const { Cell::new(None) };
    /// How many routed bodies run now (`PluginHost::lent`).
    static BODIES: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn in_body() -> bool {
    BODIES.get() > 0
}

/// Our port's body run inside the patched method, with the host lent to its hooks.
fn body<R>(f: impl FnOnce() -> R) -> R {
    BODIES.set(BODIES.get() + 1);
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            BODIES.set(BODIES.get() - 1);
        }
    }
    let _done = Done;
    f()
}

/// Runs `f` (the managed call) as the routed call of `site` on entity `ent`.
pub(crate) fn routing<R>(site: Site, ent: u64, f: impl FnOnce() -> R) -> R {
    let prev = ROUTING.with(|r| r.replace(Some((site, ent))));
    let out = f();
    ROUTING.with(|r| r.set(prev));
    out
}

/// The stand-in body of a routed method was reached; what runs is the site's `Kind`. "Now" is on
/// the world the call site holds, its result into `ret`, between the prefixes and the postfixes;
/// queued calls run after the managed call.
pub(crate) extern "C" fn original(a: *mut RouteAbi) {
    if a.is_null() {
        return;
    }
    guarded(|| {
        // SAFETY: valid for the call, strings included.
        let a = unsafe { &mut *a };
        let Some(site) = Site::from_key(&arg(a.site)) else { return };
        let call = Route::of(a);
        let own = ROUTING.with(|r| r.get() == Some((site, call.ent)) && r.take().is_some());
        let kind = site.kind();
        let ran = match own {
            true => body(|| read_view(|v| v.own_body(site, &call))),
            false if kind == Kind::Query => body(|| read_view(|v| v.original(site, &call))),
            false => None,
        };
        match ran {
            Some(ret) => a.ret = ret,
            None if kind != Kind::Query => push(|fx| fx.calls.push((site, call))),
            None => {}
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_bits_toggle() {
        for &s in Site::ALL {
            assert_eq!(Site::from_key(s.key()), Some(s));
        }
        assert!(!patched(Site::BasePlayerTeleport));
        set_patched(Site::BasePlayerTeleport, true);
        assert!(patched(Site::BasePlayerTeleport) && !patched(Site::BaseEntitySignalBroadcast));
        set_patched(Site::BasePlayerTeleport, false);
        assert!(!patched(Site::BasePlayerTeleport));
    }
}
