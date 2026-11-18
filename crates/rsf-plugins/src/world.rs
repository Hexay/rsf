//! What the managed side may read of the server's world during a call: entity snapshots for
//! proxies (`FindObjectsOfType`, hook arguments) and the sky clock. The server installs a
//! [`WorldView`] around each call (`with_view`); outside one, reads come back empty.

use std::cell::Cell;

/// One networked entity as a proxy needs it (dotnet/RsfHost/Native.cs `EntityInfo`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityInfo {
    pub net_id: u64,
    pub prefab_id: u32,
    /// `BaseEntity.flags`.
    pub flags: i32,
    /// `OwnerID`.
    pub owner_id: u64,
    /// A player's SteamID; 0 for other entities.
    pub user_id: u64,
    pub position: [f32; 3],
    /// Euler degrees.
    pub rotation: [f32; 3],
    /// `BaseCombatEntity.health` (0 for non-combat entities).
    pub health: f32,
    /// Parent entity's net id (0 = none).
    pub parent: u64,
    /// `net.group.ID` ([`NO_GROUP`] = none; 0 is the global group).
    pub group: u32,
    /// A player's `eyes.bodyRotation` (x, y, z, w); zero for other entities.
    pub eyes: [f32; 4],
}

pub const NO_GROUP: u32 = u32::MAX;

/// What `HostApi.terrain` samples, by kind byte (Standin/Impl/Terrain.cs uses the same numbers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    /// 0: `TerrainHeightMap.GetHeight(Vector3)`.
    Height,
    /// 1: `TerrainWaterMap.GetHeight(Vector3)`.
    WaterMap,
    /// 2: `TerrainTopologyMap.GetTopology(Vector3)`: the bit mask.
    Topology,
    /// 3: `WaterLevel.GetWaterLevel(pos, waves: false)`.
    WaterLevel,
    /// `BIOME | mask`: `TerrainBiomeMap.GetBiome(pos, mask)`, mask = the 6 `TerrainBiome.Enum` bits.
    Biome(i32),
}

impl Terrain {
    pub const BIOME: u8 = 0x40;

    pub fn from_u8(v: u8) -> Option<Self> {
        if v & 0xC0 == Self::BIOME {
            return Some(Self::Biome(i32::from(v & 0x3F)));
        }
        [Self::Height, Self::WaterMap, Self::Topology, Self::WaterLevel].get(v as usize).copied()
    }
}

/// `TOD_Sky.Cycle`: hour and date; `SunriseTime`/`SunsetTime` are read-only (ignored on a set).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkyTime {
    pub hour: f32,
    pub day: i32,
    pub month: i32,
    pub year: i32,
    pub sunrise: f32,
    pub sunset: f32,
}

/// `Climate.Update`'s result: `WeatherState` (wind, rain, thunder, rainbow, fogginess, coverage),
/// `WeatherStateBlend`, `WeatherSeedPrevious/Target/Next` and the picked presets' indices into
/// truth weather.json's non-null presets (-1: none of the rolled type).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherInfo {
    pub state: [f32; 6],
    pub blend: f32,
    pub seeds: [u32; 3],
    pub picks: [i32; 3],
}

pub trait WorldView {
    /// Every networked entity.
    fn entities(&mut self, out: &mut Vec<EntityInfo>);
    fn entity(&mut self, net_id: u64) -> Option<EntityInfo>;
    /// A player's entity by SteamID.
    fn player(&mut self, user_id: u64) -> Option<EntityInfo>;
    fn metabolism(&mut self, user_id: u64) -> Option<crate::reads::Metabolism>;
    /// A player's items, main then belt then wear.
    fn inventory(&mut self, user_id: u64, out: &mut Vec<crate::reads::ItemInfo>);
    fn sky(&mut self) -> Option<SkyTime>;
    /// A team by id, or a player's by SteamID (`by_user`): `[id, leader, members…]`, empty for none.
    fn team(&mut self, key: u64, by_user: bool, out: &mut Vec<u64>);
    /// `TerrainMeta`'s maps at world x/z ([`Terrain`]); none without a map.
    fn terrain(&mut self, kind: Terrain, x: f32, z: f32) -> Option<f64>;
    /// The SteamIDs of a network group's subscribers.
    fn subscribers(&mut self, group: u32, out: &mut Vec<u64>);
    /// A routed method's own body (our port), as its patched stand-in reached it; its result
    /// (`Route::ret`; 0 for void).
    fn original(&mut self, site: crate::sites::Site, call: &crate::sites::Route) -> f64;
    /// `original` in the routed call the server made itself (a gate: the caller's body). The
    /// server first applies what the prefixes queued so far (`take_prefix_effects`).
    fn own_body(&mut self, site: crate::sites::Site, call: &crate::sites::Route) -> f64 {
        self.original(site, call)
    }
    /// A `Physics` query's hits (casts: nearest first unless `all`); none without a physics world.
    fn physics(&mut self, _q: &crate::queries::PhysicsQuery, _out: &mut Vec<crate::queries::PhysicsHit>) {}
    /// `NavMesh.SamplePosition`; none without a navmesh.
    fn nav_sample(&mut self, _pos: [f32; 3], _max_distance: f32, _area_mask: i32) -> Option<crate::queries::NavHit> {
        None
    }
    /// A plugin's `CreateEntity` + `Spawn`; none for an unknown prefab or without a world.
    fn spawn(&mut self, _prefab_id: u32, _position: [f32; 3], _euler: [f32; 3]) -> Option<EntityInfo> {
        None
    }
    /// A storage entity's items (`container` 0) and its capacity; none without a container.
    fn container(&mut self, _net_id: u64, _out: &mut Vec<crate::reads::ItemInfo>) -> Option<i32> {
        None
    }
    /// `SpawnHandler.AllSpawnPopulations` with their distributions' counts, as
    /// `spawns::populations_json`; empty without a spawner.
    fn spawn_populations(&mut self, _out: &mut Vec<u8>) {}
    /// A player's `WaterFactor()`; 0 for other entities.
    fn water_factor(&mut self, _net_id: u64) -> f32 {
        0.0
    }
    /// The map's prefab records, each `id: u32, position, rotation, scale: [f32; 3], category
    /// length: u16, category` (little-endian); empty without a map.
    fn world_prefabs(&mut self, _out: &mut Vec<u8>) {}
    /// A player's `inventory.crafting.queue`, in order.
    fn craft_queue(&mut self, _user_id: u64, _out: &mut Vec<crate::reads::CraftInfo>) {}
    /// A gun's `primaryMagazine`: (capacity, contents, ammo item id); none for anything else.
    fn magazine(&mut self, _net_id: u64) -> Option<[i32; 3]> {
        None
    }
    /// A livestock animal's (`Genes`, `IsMale` as 0/1); none for anything else.
    fn livestock(&mut self, _net_id: u64) -> Option<[i32; 2]> {
        None
    }
    /// A server convar's value by lowercase full name, after setting it to `set` (the server's
    /// own `Command.Set`); none for an unknown name.
    fn convar(&mut self, _name: &str, _set: Option<&str>) -> Option<String> {
        None
    }
    /// The server's weather this frame; none without weather presets or a TOD clock.
    fn weather(&mut self) -> Option<WeatherInfo> {
        None
    }
}

thread_local! {
    static VIEW: Cell<Option<*mut (dyn WorldView + 'static)>> = const { Cell::new(None) };
}

/// Runs `f` with `view` readable by host callbacks on this thread.
pub fn with_view<R>(view: &mut dyn WorldView, f: impl FnOnce() -> R) -> R {
    // Gotcha: the host may boot on one thread (Sim::new) and be called from another (the sim's).
    if let Err(e) = crate::altstack::ensure_large() {
        tracing::error!("plugins: {e}");
    }
    // SAFETY: the pointer is only dereferenced by `read_view` on this thread while `f` runs, and
    // `view` outlives `f`; the guard restores the previous value even on unwind.
    let ptr: *mut (dyn WorldView + 'static) = unsafe { std::mem::transmute(view) };
    let prev = VIEW.with(|v| v.replace(Some(ptr)));
    struct Restore(Option<*mut (dyn WorldView + 'static)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            VIEW.with(|v| v.set(self.0));
        }
    }
    let _restore = Restore(prev);
    f()
}

/// `f` over the current view, or None outside `with_view`.
pub(crate) fn read_view<R>(f: impl FnOnce(&mut dyn WorldView) -> R) -> Option<R> {
    let ptr = VIEW.with(|v| v.take())?;
    // SAFETY: set by `with_view` for the duration of the enclosing call; taken (not copied) so a
    // re-entrant read sees None instead of aliasing it.
    let r = f(unsafe { &mut *ptr });
    VIEW.with(|v| v.set(Some(ptr)));
    Some(r)
}
