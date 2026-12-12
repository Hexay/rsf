//! Ours' side: the scenario's commands on the harness, and each `rsf.dumpio` as the tap prints it.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseCombat, BaseEntity, BaseNetworkable, BasePlayer, Entity as ProtoEntity};
use rsf_proto::generated::unityengine::Vector3;

use super::super::harness::Harness;
use super::log::{Block, State, first_ent, hex};
use crate::entity::Networkable;
use crate::entity::bounds::StoredRotation;
use crate::io::{IoState, with_io};
use crate::math::Vec3;

/// The NPC loadouts for `NPCPlayer.ServerInit` (`RSF_IO_SPAWNGROUPS`, default the truth's dump).
fn npc_defs(w: &mut World) {
    if w.get_resource::<crate::spawn_group::NpcDefs>().is_some() {
        return;
    }
    let path = std::env::var("RSF_IO_SPAWNGROUPS").unwrap_or_else(|_| format!("{}/truth/26139947/spawngroups.json", super::OUT));
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap();
    let defs = crate::spawn_group::NpcDefs::parse(&json, w.resource());
    w.insert_resource(defs);
}

pub struct Run {
    pub h: Harness,
    tags: BTreeMap<String, Entity>,
    /// Vanilla's dumps: where each tag stood (its first `ent` line).
    vanilla: Vec<Block>,
    pub blocks: Vec<Block>,
}

impl Run {
    pub fn new(h: Harness, vanilla: Vec<Block>) -> Self {
        Self { h, tags: BTreeMap::new(), vanilla, blocks: Vec::new() }
    }

    /// Each tag's net id.
    pub fn ids(&self) -> Vec<(String, u64)> {
        let w = self.h.sim.world();
        self.tags.iter().filter_map(|(t, &e)| Some((t.clone(), w.get::<crate::entity::Networkable>(e)?.id.0))).collect()
    }

    fn id(&self, tag: &str) -> Option<u64> {
        let e = *self.tags.get(tag)?;
        self.h.sim.world().get::<Networkable>(e).map(|n| n.id.0)
    }

    /// Vanilla's pose of `tag` (position, rotation bits) when its dump has it.
    fn pose(&self, tag: &str) -> Option<(Vec3, rsf_physics::Quat, Vec<String>)> {
        let v = first_ent(&self.vanilla, tag)?;
        let f = |i: usize| hex(&v[i]).map(f32::from_bits);
        let pos = Vec3::new(f(1)?, f(2)?, f(3)?);
        let q = rsf_physics::Quat { x: f(4)?, y: f(5)?, z: f(6)?, w: f(7)? };
        Some((pos, q, v.clone()))
    }

    fn spawn(&mut self, tag: &str, path: &str, x: f32, z: f32, yaw: f32, id: Option<u64>) {
        let pose = self.pose(tag);
        let w = self.h.sim.world_mut();
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap_or_else(|| panic!("no prefab {path}"));
        let npc = w.resource::<crate::truth::Prefabs>().get(prefab).is_some_and(|p| p.is("BasePlayer"));
        if npc {
            let (pos, _, v) = pose.expect("an NPC needs its dumped pose");
            let msg = ProtoEntity {
                base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(id.unwrap()), group: 0, prefab_id: prefab })),
                base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x: pos.x, y: pos.y, z: pos.z }, ..Default::default() })),
                base_combat: Some(Box::new(BaseCombat { health: f32::from_bits(hex(&v[8]).unwrap()), ..Default::default() })),
                base_player: Some(Box::new(BasePlayer { userid: v[12].parse().unwrap(), ..Default::default() })),
                ..Default::default()
            };
            crate::npc::spawn::spawn(w, id.unwrap(), prefab, msg, None);
            let e = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(id.unwrap())];
            npc_defs(w);
            crate::spawn_group::npc_init_shared(w, e);
            crate::spawn_group::npc_server_init(w, e);
            self.tags.insert(tag.to_owned(), e);
            return;
        }
        // vanilla's net id: the census keys the jitter draws by it
        if let Some(id) = id {
            w.resource_mut::<crate::entity::NetIds>().take_next_as(id);
        }
        let stored = pose.as_ref().map(|p| StoredRotation::new(p.1));
        let pos = pose.as_ref().map_or(Vec3::new(x, 0.0, z), |p| p.0);
        let rot = stored.map_or(Vec3::new(0.0, yaw, 0.0), |s| s.euler);
        let e = crate::entity::spawn::create_prefab(w, prefab, pos, rot, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        if let Some(s) = stored {
            w.entity_mut(e).insert(s);
        }
        crate::building::unplanned::before_server_init(w, e);
        crate::lifecycle::server_init(w, e);
        self.tags.insert(tag.to_owned(), e);
    }

    fn call(&mut self, tag: &str, method: &str, args: &[&str]) {
        let Some(id) = self.id(tag) else { return };
        let e = self.tags[tag];
        let first = args.first().and_then(|t| self.id(t));
        let w = self.h.sim.world_mut();
        let arg = |i: usize| args.get(i).copied().unwrap_or("");
        match method {
            "Kill" => crate::entity::kill::kill(w, e),
            "BeginRotate" => with_io(w, |io| rsf_io::gearbox::begin_rotate(io, id, first.unwrap())),
            "CancelRotate" => with_io(w, |io| rsf_io::gearbox::cancel_player_rotation(io, id)),
            "ResetIOState" => with_io(w, |io| rsf_io::virt::reset_io_state(io, id)),
            "SetFrequency" => with_io(w, |io| rsf_io::rf::set_frequency(io, id, arg(0).parse().unwrap())),
            "SetBranchOffPower" => with_io(w, |io| rsf_io::dividers::branch_set_branch_off_power(io, id, arg(0).parse().unwrap())),
            "SetSwitch" => with_io(w, |io| rsf_io::switches::switch_set_switch(io, id, arg(0) == "true")),
            "Press" => with_io(w, |io| rsf_io::monument::press_press(io, id)),
            "SwitchPressed" => with_io(w, |io| rsf_io::switches::timer_switch_pressed(io, id)),
            "SetPeacekeepermode" => with_io(w, |io| rsf_io::turret::set_peacekeeper_mode(io, id, arg(0) == "true")),
            "SetCharge" => with_io(w, |io| rsf_io::battery::set_charge(io, id, arg(0).parse().unwrap())),
            "Disconnect" => {
                with_io(w, |io| rsf_io::conn::disconnect(io, id, arg(0).parse().unwrap(), arg(1) == "true"));
            }
            "PlayerStoppedLooting" => crate::autoturret::weapon::player_stopped_looting(w, e),
            m => panic!("rsf.call {m}: not in the table"),
        }
    }

    /// `rsf.give`: `CreateByName` (no virgin spawn), `MoveToContainer(slot)`.
    fn give(&mut self, tag: &str, name: &str, amount: i32, slot: i32) {
        let Some(&e) = self.tags.get(tag) else { return };
        let w = self.h.sim.world_mut();
        let itemid = w.resource::<crate::truth::ItemDefinitions>().by_name(name).unwrap().itemid;
        let mut item = crate::item_create::create(w, itemid, amount).unwrap();
        let mut inv = w.entity_mut(e).take::<crate::loot::LootInventory>().unwrap();
        let rest = if slot >= 0 {
            item.position = slot;
            let ok = inv.0.can_accept_item(w.resource::<crate::truth::ItemDefinitions>(), &item, slot);
            if ok { inv.0.insert(item).err() } else { Some(item) }
        } else {
            crate::loot::move_to(w, &mut inv.0, item)
        };
        inv.0.dirty = true;
        w.entity_mut(e).insert(inv);
        println!("give {tag} {name}: {}", rest.is_none());
    }

    /// `rsf.auth <turret> <player>`: the NPC's userID onto the turret's list.
    fn auth(&mut self, turret: &str, who: &str) {
        let user = self.pose(who).and_then(|p| p.2[12].parse::<u64>().ok()).expect("a dumped userID");
        let e = self.tags[turret];
        if let Some(mut a) = self.h.sim.world_mut().get_mut::<crate::io::turret::TurretAuth>(e) {
            a.0.push(user);
        }
    }

    pub fn line(&mut self, (cmd, id): &(String, Option<u64>), dump: &mut State) {
        let a: Vec<&str> = cmd.split_whitespace().collect();
        match a[0] {
            "rsf.spawn" => {
                let yaw = a.get(5).map_or(0.0, |y| y.parse().unwrap());
                self.spawn(a[1], a[2], a[3].parse().unwrap(), a[4].parse().unwrap(), yaw, *id);
            }
            "rsf.give" => self.give(a[1], a[2], a[3].parse().unwrap(), a.get(4).map_or(-1, |s| s.parse().unwrap())),
            "rsf.auth" => self.auth(a[1], a[2]),
            "rsf.wire" => {
                let (Some(from), Some(to)) = (self.id(a[1]), self.id(a[3])) else { return };
                let (o, i) = (a[2].parse().unwrap(), a[4].parse().unwrap());
                with_io(self.h.sim.world_mut(), |io| rsf_io::conn::connect_to(io, from, to, o, i));
            }
            "rsf.call" => self.call(a[1], a[2], &a[3..]),
            "rsf.set" if a[2] == "timerLength" => {
                let id = self.id(a[1]).unwrap();
                with_io(self.h.sim.world_mut(), |io| {
                    if let Kind::Timer(t) = &mut io.m(id).kind {
                        t.timer_length = a[3].parse().unwrap();
                    }
                });
            }
            "rsf.dumpio" => {
                *dump = self.dump();
                let b = super::check::ours_block(self.h.sim.world(), &self.tags);
                self.blocks.push(b);
            }
            // AI is not ported: `ai.think false` is ours' default
            "ai.think" => {}
            // no solar/time-of-day node is in a world scenario yet
            "env.time" => {}
            c => panic!("{c}: not in the table"),
        }
    }

    fn dump(&self) -> State {
        let w = self.h.sim.world();
        let mut out = State::new();
        let io = w.get_resource::<IoState>().map(|s| &s.io);
        for (tag, &e) in &self.tags {
            let Some(id) = w.get::<Networkable>(e).map(|n| n.id.0) else { continue };
            // NPC sentries are IOEntities without inputs: no rsf-io node, energy 0
            if crate::deployable::ctx::is(w, e, "NPCAutoTurret") {
                out.insert(tag.clone(), ("NPCAutoTurret".into(), 0, crate::deployable::ctx::flags(w, e), 0f32.to_bits()));
                continue;
            }
            let Some(io) = io else { continue };
            // a door's node is only a target (no IOEntity: vanilla's dump skips it)
            let Some(n) = io.nodes.get(&id).filter(|n| n.ty != "Door") else { continue };
            let charge = match &n.kind {
                Kind::Battery(b) => b.rust_watt_seconds,
                _ => 0.0,
            };
            out.insert(tag.clone(), (n.ty.clone(), n.current_energy, crate::deployable::ctx::flags(w, e), charge.to_bits()));
        }
        out
    }
}
