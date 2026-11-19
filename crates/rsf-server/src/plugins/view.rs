//! What a managed call may read of the world (`rsf_plugins::WorldView`): entity snapshots for
//! proxies and hook arguments, and the sky clock; a routed method's body runs through it.

use bevy_ecs::prelude::*;
use rsf_plugins::{EntityInfo, ItemInfo, Route, Site, SkyTime, Terrain, WorldView};

use crate::entity::inventory::PlayerInventory;

use crate::entity::player::Player;
use crate::entity::groups::{Groups, SubscriberIndex};
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, Transform};

pub(super) struct View<'w>(pub &'w mut World);

impl WorldView for View<'_> {
    fn entities(&mut self, out: &mut Vec<EntityInfo>) {
        let Some(index) = self.0.get_resource::<NetIndex>() else { return };
        let mut ids: Vec<(NetId, Entity)> = index.0.iter().map(|(&id, &e)| (id, e)).collect();
        ids.sort_unstable_by_key(|&(id, _)| id.0);
        out.extend(ids.into_iter().filter_map(|(_, e)| info(self.0, e)));
    }

    fn entity(&mut self, net_id: u64) -> Option<EntityInfo> {
        let e = *self.0.get_resource::<NetIndex>()?.0.get(&NetId(net_id))?;
        info(self.0, e)
    }

    fn player(&mut self, user_id: u64) -> Option<EntityInfo> {
        info(self.0, crate::admin::find_by_id(self.0, user_id)?)
    }

    fn metabolism(&mut self, user_id: u64) -> Option<rsf_plugins::Metabolism> {
        let e = crate::admin::find_by_id(self.0, user_id)?;
        let mut m = self.0.get::<crate::metabolism::Metabolism>(e)?.clone();
        Some(m.all_mut().map(|a| [a.value, a.min, a.max]))
    }

    fn inventory(&mut self, user_id: u64, out: &mut Vec<ItemInfo>) {
        let Some(inv) = crate::admin::find_by_id(self.0, user_id).and_then(|e| self.0.get::<PlayerInventory>(e)) else { return };
        for (container, c) in inv.containers.0.iter().enumerate() {
            out.extend(c.items.iter().map(|i| item_info(i, container as i32)));
        }
    }

    fn container(&mut self, net_id: u64, out: &mut Vec<ItemInfo>) -> Option<i32> {
        let (id, slot) = corpse_slot(net_id);
        let e = *self.0.get_resource::<NetIndex>()?.0.get(&NetId(id))?;
        let c = match slot {
            Some(k) => self.0.get::<crate::combat::corpse::PlayerCorpse>(e)?.containers.get(k)?,
            None => &self.0.get::<crate::loot::LootInventory>(e)?.0,
        };
        out.extend(c.items.iter().map(|i| item_info(i, 0)));
        Some(c.capacity)
    }

    fn sky(&mut self) -> Option<SkyTime> {
        sky(self.0)
    }

    fn team(&mut self, key: u64, by_user: bool, out: &mut Vec<u64>) {
        let Some(teams) = self.0.get_resource::<crate::teams::Teams>() else { return };
        let id = if by_user { teams.players_team(key) } else { Some(key) };
        if let Some(t) = id.and_then(|id| teams.find(id)) {
            out.extend([t.id, t.leader]);
            out.extend(&t.members);
        }
    }

    fn terrain(&mut self, kind: Terrain, x: f32, z: f32) -> Option<f64> {
        let w = &*self.0;
        let layers = || w.get_resource::<crate::world::layers::TerrainLayers>();
        Some(match kind {
            Terrain::Height => w.get_resource::<crate::world::WorldInfo>()?.height.height(x, z).into(),
            Terrain::WaterMap => layers()?.water.as_ref()?.water_height(x, z).into(),
            Terrain::Topology => {
                let l = layers()?;
                l.topology.topology(l.normalize(x), l.normalize(z)).into()
            }
            Terrain::WaterLevel => layers()?.water_level(x, z).into(),
            Terrain::Biome(mask) => {
                let l = layers()?;
                l.biome.biome(l.normalize(x), l.normalize(z), mask).into()
            }
        })
    }

    fn subscribers(&mut self, group: u32, out: &mut Vec<u64>) {
        let w = &*self.0;
        let (Some(groups), Some(index)) = (w.get_resource::<Groups>(), w.get_resource::<SubscriberIndex>()) else { return };
        let users = groups.subscribers(group).iter().filter_map(|c| index.0.get(c)).filter_map(|&e| w.get::<Player>(e));
        out.extend(users.map(|p| p.userid));
    }

    fn original(&mut self, site: Site, call: &Route) -> f64 {
        super::route::original(self.0, site, call)
    }

    /// The prefixes' effects land first, as a prefix's writes and calls do in vanilla.
    fn own_body(&mut self, site: Site, call: &Route) -> f64 {
        super::effects::apply(self.0, rsf_plugins::take_prefix_effects());
        if site.kind() != rsf_plugins::sites::Kind::Gate {
            return super::route::original(self.0, site, call);
        }
        super::route_gate::run_own(self.0, site, call);
        1.0
    }

    fn physics(&mut self, q: &rsf_plugins::PhysicsQuery, out: &mut Vec<rsf_plugins::PhysicsHit>) {
        super::queries::physics(self.0, q, out);
    }

    fn nav_sample(&mut self, pos: [f32; 3], max_distance: f32, _area_mask: i32) -> Option<rsf_plugins::NavHit> {
        super::queries::nav_sample(self.0, pos, max_distance)
    }

    fn water_factor(&mut self, net_id: u64) -> f32 {
        let Some(&e) = self.0.get_resource::<NetIndex>().and_then(|i| i.0.get(&NetId(net_id))) else { return 0.0 };
        if self.0.get::<crate::entity::player::Player>(e).is_none() {
            return 0.0;
        }
        crate::metabolism::environment::water_factor(self.0, e)
    }

    fn world_prefabs(&mut self, out: &mut Vec<u8>) {
        let Some(info) = self.0.get_resource::<crate::world::WorldInfo>() else { return };
        for p in &info.prefabs {
            out.extend(p.id.to_le_bytes());
            for v in [&p.position, &p.rotation, &p.scale] {
                out.extend([v.x, v.y, v.z].iter().flat_map(|f| f.to_le_bytes()));
            }
            let cat = p.category.as_deref().unwrap_or_default().as_bytes();
            out.extend((cat.len() as u16).to_le_bytes());
            out.extend(cat);
        }
    }

    fn craft_queue(&mut self, user_id: u64, out: &mut Vec<rsf_plugins::CraftInfo>) {
        let Some(c) = crate::admin::find_by_id(self.0, user_id).and_then(|e| self.0.get::<crate::craft::crafter::ItemCrafter>(e)) else { return };
        out.extend(c.queue.iter().map(|t| rsf_plugins::CraftInfo {
            item_id: t.itemid,
            amount: t.amount,
            task_uid: t.task_uid,
            skin: t.skin_id,
            num_crafted: t.num_crafted,
            cancelled: t.cancelled.into(),
            end_time: t.end_time,
        }));
    }

    fn magazine(&mut self, net_id: u64) -> Option<[i32; 3]> {
        let e = *self.0.get_resource::<NetIndex>()?.0.get(&NetId(net_id))?;
        let m = self.0.get::<crate::guns::magazine::Magazine>(e)?;
        Some([m.capacity, m.contents, m.ammo_type])
    }

    fn livestock(&mut self, net_id: u64) -> Option<[i32; 2]> {
        let e = *self.0.get_resource::<NetIndex>()?.0.get(&NetId(net_id))?;
        let n = self.0.get::<crate::entity::Networkable>(e)?;
        self.0.get_resource::<crate::truth::Prefabs>()?.get(n.prefab_id).filter(|p| p.is("LivestockAnimal"))?;
        let s = crate::livestock::sync::of(self.0, e);
        Some([s.genes, s.is_male.into()])
    }

    fn convar(&mut self, name: &str, set: Option<&str>) -> Option<String> {
        crate::conn::convars::get_or_set(self.0, name, set)
    }

    fn weather(&mut self) -> Option<rsf_plugins::WeatherInfo> {
        let w = crate::metabolism::weather::state(self.0)?;
        let f = w.state;
        Some(rsf_plugins::WeatherInfo {
            state: [f.wind, f.rain, f.thunder, f.rainbow, f.fogginess, f.coverage],
            blend: w.blend,
            seeds: w.seeds,
            picks: w.picks.map(|p| p.map_or(-1, |i| i as i32)),
        })
    }

    fn spawn_populations(&mut self, out: &mut Vec<u8>) {
        out.extend(crate::populate::plugin::populations_json(self.0).into_bytes());
    }

    fn spawn(&mut self, prefab_id: u32, [x, y, z]: [f32; 3], [rx, ry, rz]: [f32; 3]) -> Option<EntityInfo> {
        // A player needs a connection or a bot's setup (scenario.rs); plugins' NPC players are not served.
        if prefab_id == crate::entity::player::PLAYER_PREFAB {
            return None;
        }
        let pos = crate::math::Vec3::new(x, y, z);
        let e = crate::entity::spawn::create_entity(self.0, prefab_id, pos, crate::math::Vec3::new(rx, ry, rz))?;
        info(self.0, e)
    }
}

/// `TOD_Sky.Cycle`; None without a sky clock.
pub(super) fn sky(world: &World) -> Option<SkyTime> {
    let c = world.get_resource::<crate::metabolism::tod::TodClock>()?.cycle;
    let (year, month, day) = c.date();
    // Without truth's tod.json: the previous fixed 7/19.
    let (sunrise, sunset) = world
        .get_resource::<crate::metabolism::sun::Sky>()
        .map_or((7.0, 19.0), |s| crate::metabolism::sun::sun_times(s, (year, month, day), c.hour));
    Some(SkyTime { hour: c.hour, day, month, year, sunrise, sunset })
}

/// `e` as a proxy sees it; None for a non-networked entity.
pub(super) fn info(world: &World, e: Entity) -> Option<EntityInfo> {
    let net = world.get::<Networkable>(e)?;
    let tf = world.get::<Transform>(e).copied().unwrap_or_default();
    let player = world.get::<Player>(e);
    let flags = player.map_or_else(|| crate::base::flags::get(world, e), |p| p.flags);
    let parent = match player {
        Some(p) => p.parent.as_ref().map_or(0, |p| p.uid),
        None => match world.get::<crate::entity::held::Held>(e).and_then(|h| h.owner) {
            Some(owner) => owner.0,
            None => crate::children::parent_of(world, e).and_then(|p| world.get::<Networkable>(p)).map_or(0, |n| n.id.0),
        },
    };
    Some(EntityInfo {
        net_id: net.id.0,
        prefab_id: net.prefab_id,
        flags,
        owner_id: owner_id(world, e),
        user_id: player.map_or(0, |p| p.userid),
        position: [tf.position.x, tf.position.y, tf.position.z],
        rotation: [tf.rotation.x, tf.rotation.y, tf.rotation.z],
        health: crate::combat::state::health(world, e),
        parent,
        group: net.group.unwrap_or(rsf_plugins::NO_GROUP),
        eyes: player.map_or([0.0; 4], |p| [p.body_rotation.x, p.body_rotation.y, p.body_rotation.z, p.body_rotation.w]),
    })
}

/// RsfHost/ContainerSync.cs's container id: a corpse's container `k` is `net id | (k + 1) << 56`.
pub(super) fn corpse_slot(id: u64) -> (u64, Option<usize>) {
    match (id >> 56) as usize {
        0 => (id, None),
        k => (id & ((1 << 56) - 1), Some(k - 1)),
    }
}

fn item_info(i: &crate::item::Item, container: i32) -> ItemInfo {
    let (condition, max_condition) = i.condition.unwrap_or_default();
    let (uid, skin, item_id, amount, slot, held) = (i.uid, i.skin, i.itemid, i.amount, i.position, i.held_entity);
    let (blueprint_target, data_int) = i.instance_data.as_deref().map_or((0, 0), |d| (d.blueprint_target, d.data_int));
    ItemInfo { uid, skin, item_id, amount, container, slot, condition, max_condition, held, blueprint_target, data_int }
}

/// `OwnerID`: a placed block's or deployable's, else a restored record's `ownerInfo`.
fn owner_id(world: &World, e: Entity) -> u64 {
    if let Some(p) = world.get::<crate::building::Placed>(e) {
        return p.owner;
    }
    world
        .get::<Restored>(e)
        .and_then(|r| r.0.owner_info.as_deref())
        .map_or(0, |o| o.steamid)
}
