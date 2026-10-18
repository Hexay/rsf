//! The simulation: one bevy_ecs `World` plus the schedule clock. No threads, sockets or wall
//! clock in here: the runtime (or a test) hands it the time and the delivered events and takes
//! back the commands, which makes every test a deterministic replay.

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::config::ServerConfig;
use crate::conn::auth::{Auth, AuthProvider};
use crate::conn::replicated::ReplicatedVars;
use crate::conn::{Connections, kick};
use crate::entity::groups::{Groups, SubscriberIndex};
use crate::entity::visibility::VisibilityGrid;
use crate::entity::{NetIds, NetIndex};
use crate::net::{Inbox, NetCommand, NetEvent, Outbox};
use crate::schedule::{
    FixedRate, HOUSEKEEPING_PERIOD, Housekeeping, Inbound, Network, add_schedules,
};
use crate::world::WorldInfo;

/// Time since the sim started, as of the current step.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct SimTime {
    pub now: Duration,
}

impl SimTime {
    /// `Time.time`-like seconds, what network times and timeouts use.
    pub fn seconds(&self) -> f32 {
        self.now.as_secs_f32()
    }
}

pub struct Sim {
    world: World,
    network: FixedRate,
    housekeeping: FixedRate,
}

impl Sim {
    pub fn new(cfg: ServerConfig, map: WorldInfo, auth: Box<dyn Auth>) -> Self {
        let mut world = World::new();
        world.insert_resource(SimTime::default());
        world.insert_resource(Inbox::default());
        world.insert_resource(Outbox::default());
        world.insert_resource(Connections::default());
        world.insert_resource(AuthProvider(auth));
        world.insert_resource(ReplicatedVars::new(&cfg));
        world.insert_resource(NetIds::default());
        world.insert_resource(NetIndex::default());
        world.insert_resource(Groups::default());
        world.insert_resource(SubscriberIndex::default());
        world.insert_resource(VisibilityGrid::vanilla());
        let network = FixedRate::new(cfg.network_period(), Duration::ZERO);
        world.insert_resource(cfg);
        world.insert_resource(map);
        crate::entity::global::spawn(&mut world);
        add_schedules(&mut world);
        Self {
            world,
            network,
            housekeeping: FixedRate::new(HOUSEKEEPING_PERIOD, Duration::ZERO),
        }
    }

    /// One loop: Inbound always, then Network and Housekeeping if due. Returns the commands.
    pub fn step(&mut self, now: Duration, events: Vec<NetEvent>) -> Vec<NetCommand> {
        self.world.resource_mut::<SimTime>().now = now;
        self.world.resource_mut::<Inbox>().0.extend(events);
        self.world.run_schedule(Inbound);
        if self.network.due(now) {
            self.world.run_schedule(Network);
        }
        if self.housekeeping.due(now) {
            self.world.run_schedule(Housekeeping);
        }
        self.world.resource_mut::<Outbox>().take()
    }

    /// The last step: process `events`, then kick everyone (ServerMgr.Shutdown's "Server
    /// Shutting Down").
    pub fn shutdown(&mut self, now: Duration, events: Vec<NetEvent>) -> Vec<NetCommand> {
        let mut out = self.step(now, events);
        let mut conns: Vec<_> = self
            .world
            .resource::<Connections>()
            .0
            .keys()
            .copied()
            .collect();
        conns.sort();
        for conn in conns {
            kick(&mut self.world, conn, "Server Shutting Down");
        }
        out.extend(self.world.resource_mut::<Outbox>().take());
        out
    }

    /// When the next fixed-rate schedule is due; the runtime sleeps until then or a packet.
    pub fn next_deadline(&self) -> Duration {
        self.network.next().min(self.housekeeping.next())
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}
