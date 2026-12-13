//! What the server told this client beyond entity snapshots: the model in
//! crates/rsf-client/README.md § State model. One reducer for the headless client and for
//! rsf-game's packet tap.

use std::collections::{HashMap, VecDeque};

use rsf_net::{Packet, Vector3};
use rsf_proto::generated::global::ModelState;
use rsf_proto::generated::protobuf::{Item, ItemContainer, MapNoteList, PlayerModifiers, PlayerTeam, RespawnInformation};

use super::{ConsoleEvent, Depth, EntityEvent, Event, ItemEvent, MsgError, PlayerEvent, SocialEvent, VehicleEvent, Vitals, console, decode};
use crate::client::Client;
use crate::world::EntityCache;

impl Client {
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Everything the server sent since the last call, in arrival order.
    pub fn drain_events(&mut self) -> impl Iterator<Item = Envelope> + '_ {
        self.session.drain_events()
    }
}

/// Events kept for a consumer that stopped draining; the oldest go first.
const EVENT_CAP: usize = 8192;

/// One value per entity, dropped with the entity.
pub type Store<T> = HashMap<u64, T>;

#[derive(Debug, Clone, PartialEq)]
pub struct Envelope {
    /// The entity the RPC was sent on; 0 for a message without one (console, effects).
    pub entity: u64,
    pub event: Event,
}

/// The latest value of everything an entity's RPCs replace wholesale.
#[derive(Debug, Default)]
pub struct Stores {
    pub model_state: Store<ModelState>,
    /// A player's belt and wear as its group sees them, by `PlayerInventory.Type`.
    pub containers: Store<[Option<ItemContainer>; 3]>,
    pub aim_dir: Store<Vector3>,
    /// (`Animator` state hash, additive) of the montage playing.
    pub montage: Store<(i32, bool)>,
    pub ai_state: Store<i32>,
    /// A driven vehicle's last update.
    pub vehicle: Store<VehicleEvent>,
    /// A dropped item's stack.
    pub world_item: Store<Item>,
}

impl Stores {
    fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.model_state.retain(|id, _| keep(*id));
        self.containers.retain(|id, _| keep(*id));
        self.aim_dir.retain(|id, _| keep(*id));
        self.montage.retain(|id, _| keep(*id));
        self.ai_state.retain(|id, _| keep(*id));
        self.vehicle.retain(|id, _| keep(*id));
        self.world_item.retain(|id, _| keep(*id));
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CraftTask {
    pub task: i32,
    pub item: i32,
    pub amount: i32,
    pub skin: u64,
    /// Seconds per item once started.
    pub seconds: Option<f32>,
}

/// Our own player, from the RPCs only its owner gets.
#[derive(Debug, Default)]
pub struct Own {
    /// Between `StartLoading` and `FinishLoading`.
    pub loading: bool,
    pub vitals: Vitals,
    pub modifiers: Option<PlayerModifiers>,
    /// `OnDied` seen and no `StartLoading` since.
    pub dead: bool,
    pub respawn: Option<RespawnInformation>,
    pub team: Option<PlayerTeam>,
    /// (leader name, leader userid, team id) of the invite waiting for an answer.
    pub team_invite: Option<(String, u64, u64)>,
    pub markers: Option<MapNoteList>,
    /// In queue order.
    pub crafting: Vec<CraftTask>,
    pub active_workbench: u64,
    /// Blueprint item ids unlocked while connected (the full set is in the own snapshot).
    pub unlocked: Vec<i32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub rpcs: u64,
    pub typed: u64,
    /// Read by census layout only.
    pub layout: u64,
    /// Names the census does not hold.
    pub unknown: u64,
    pub errors: u64,
    pub events_dropped: u64,
}

#[derive(Debug, Default)]
pub struct Session {
    pub own: Own,
    pub stores: Stores,
    /// `ConsoleReplicatedVars`: the server's replicated convars.
    pub convars: HashMap<String, String>,
    pub stats: Stats,
    pub last_error: Option<MsgError>,
    /// Name ids the census does not hold, and how often each came.
    pub unknown: HashMap<u32, u64>,
    events: VecDeque<Envelope>,
}

impl Session {
    /// Applies one server packet. `cache` has already taken it: it names our player and which
    /// entities are still networked.
    pub fn apply(&mut self, cache: &EntityCache, packet: &Packet) {
        let own = cache.own_player().map(|e| e.id);
        match packet {
            Packet::RpcMessage(m) => {
                self.stats.rpcs += 1;
                match decode(m) {
                    None => {
                        self.stats.unknown += 1;
                        *self.unknown.entry(m.name_id).or_default() += 1;
                    }
                    Some(Err(e)) => {
                        self.stats.errors += 1;
                        self.last_error = Some(e);
                    }
                    Some(Ok((depth, event))) => {
                        match depth {
                            Depth::Typed => self.stats.typed += 1,
                            Depth::Layout => self.stats.layout += 1,
                        }
                        self.fold(m.entity, own == Some(m.entity), &event);
                        self.push(m.entity, event);
                    }
                }
            }
            Packet::Effect(e) => self.push(0, Event::Effect(Box::new(e.0.clone()))),
            Packet::ConsoleCommandS2C(c) => match console::parse(&c.0) {
                Ok(event) => {
                    self.fold_console(&event);
                    self.push(0, Event::Console(event));
                }
                Err(_) => self.stats.errors += 1,
            },
            Packet::ConsoleMessage(c) => self.push(0, Event::ConsoleLine(c.0.clone())),
            Packet::ConsoleReplicatedVars(v) => self.convars.extend(v.0.iter().cloned()),
            Packet::EntityDestroy(_) | Packet::GroupLeave(_) | Packet::GroupDestroy(_) => {
                self.stores.retain(|id| cache.get(id).is_some());
            }
            _ => {}
        }
    }

    fn push(&mut self, entity: u64, event: Event) {
        if self.events.len() == EVENT_CAP {
            self.events.pop_front();
            self.stats.events_dropped += 1;
        }
        self.events.push_back(Envelope { entity, event });
    }

    /// Everything since the last drain, in arrival order.
    pub fn drain_events(&mut self) -> impl Iterator<Item = Envelope> + '_ {
        self.events.drain(..)
    }

    pub fn pending_events(&self) -> usize {
        self.events.len()
    }

    fn fold(&mut self, entity: u64, ours: bool, event: &Event) {
        match event {
            Event::Player(e) => self.fold_player(entity, ours, e),
            Event::Item(ItemEvent::Container(u)) => {
                if let (Ok(ty), Some(c)) = (usize::try_from(u.r#type), u.container.first())
                    && ty < 3
                {
                    self.stores.containers.entry(entity).or_default()[ty] = Some(c.clone());
                }
            }
            Event::Item(ItemEvent::WorldItem(u)) => {
                if let Some(item) = u.item.as_deref() {
                    self.stores.world_item.insert(entity, item.clone());
                }
            }
            Event::Entity(EntityEvent::AimDir { dir, .. }) => _ = self.stores.aim_dir.insert(entity, dir.clone()),
            Event::Entity(EntityEvent::Montage { state, additive }) => _ = self.stores.montage.insert(entity, (*state, *additive)),
            Event::Entity(EntityEvent::MontageStopped) => _ = self.stores.montage.remove(&entity),
            Event::Entity(EntityEvent::AiState(s)) => _ = self.stores.ai_state.insert(entity, *s),
            Event::Vehicle(
                v @ (VehicleEvent::ModularCar { .. }
                | VehicleEvent::Bike { .. }
                | VehicleEvent::Snowmobile { .. }
                | VehicleEvent::Submarine { .. }
                | VehicleEvent::Horse { .. }
                | VehicleEvent::Train { .. }
                | VehicleEvent::BatteringRam { .. }),
            ) => _ = self.stores.vehicle.insert(entity, v.clone()),
            Event::Social(e) if ours => self.fold_social(e),
            _ => {}
        }
    }

    fn fold_player(&mut self, entity: u64, ours: bool, event: &PlayerEvent) {
        if let PlayerEvent::ModelState(m) = event {
            self.stores.model_state.insert(entity, (**m).clone());
        }
        if !ours {
            return;
        }
        let own = &mut self.own;
        match event {
            PlayerEvent::StartLoading | PlayerEvent::StartLoadingQuick(_) => {
                own.loading = true;
                own.dead = false;
            }
            PlayerEvent::FinishLoading => own.loading = false,
            PlayerEvent::Metabolism(m) => own.vitals.load(m),
            PlayerEvent::Modifiers(m) => own.modifiers = Some((**m).clone()),
            PlayerEvent::Died => own.dead = true,
            PlayerEvent::RespawnInformation(r) => own.respawn = Some((**r).clone()),
            PlayerEvent::ActiveWorkbench(id) => own.active_workbench = *id,
            PlayerEvent::UnlockedBlueprint(Some(item)) if *item != 0 => own.unlocked.push(*item),
            _ => {}
        }
    }

    fn fold_social(&mut self, event: &SocialEvent) {
        let own = &mut self.own;
        match event {
            SocialEvent::Team(t) => own.team = Some((**t).clone()),
            SocialEvent::TeamCleared => own.team = None,
            SocialEvent::TeamInvite { leader_name, leader, team } => {
                own.team_invite = (*team != 0).then(|| (leader_name.clone(), *leader, *team));
            }
            SocialEvent::Markers(m) => own.markers = Some((**m).clone()),
            _ => {}
        }
    }

    fn fold_console(&mut self, event: &ConsoleEvent) {
        let queue = &mut self.own.crafting;
        match *event {
            ConsoleEvent::CraftAdded { task, item, amount, skin } => queue.push(CraftTask { task, item, amount, skin, seconds: None }),
            ConsoleEvent::CraftStarted { task, seconds, amount } => {
                if let Some(t) = queue.iter_mut().find(|t| t.task == task) {
                    t.seconds = Some(seconds);
                    t.amount = amount;
                }
            }
            // One item of the task is done and `amount` are left: the next `craft_start` follows.
            ConsoleEvent::CraftDone { task, finished: true, amount } if amount > 0 => {
                if let Some(t) = queue.iter_mut().find(|t| t.task == task) {
                    t.seconds = None;
                    t.amount = amount;
                }
            }
            ConsoleEvent::CraftDone { task, .. } => queue.retain(|t| t.task != task),
            ConsoleEvent::CraftFastTracked { task } => {
                if let Some(i) = queue.iter().position(|t| t.task == task) {
                    let t = queue.remove(i);
                    queue.insert(0, t);
                }
            }
            _ => {}
        }
    }
}
