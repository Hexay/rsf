//! `--connect 127.0.0.1:<port>`: joins a local server through `rsf-client` (loopback only, its
//! own check) on a thread with a tokio runtime, forwards every decoded server packet to the
//! entity feed, and ticks the game's predicted player out at the client's tick rate.
//!
//! Corrections: a server `ForcePositionTo*` moves the client's mover at once; until the game has
//! applied the same number of corrections (it counts them from the forwarded packets) ticks
//! carry the forced position, never a stale prediction. While asleep (spawn, respawn) the mover
//! holds the server's position and presses JUMP on alternate ticks to wake. Game actions
//! (`LiveLink::act`) are applied between ticks.

use bevy::log::{error, info, warn};
use crossbeam_channel::{Receiver, Sender, unbounded};
use rsf_client::movement::{ON_GROUND, buttons};
use rsf_client::{Action, Auth, Client, ClientOptions, DevAuth, resolve_target};
use rsf_net::{Packet, Vector3};
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// rsf-client's dev SteamID (`+rsf.moderators` takes it for admin console commands).
pub const DEV_USERID: u64 = 76_561_197_960_265_728;

pub struct LiveOptions {
    pub target: String,
    /// `steam` (vanilla; Steam must be running) or `dev` (rsf-server).
    pub auth: String,
    pub name: String,
}

/// What the game wants the next tick to say (Unity space).
#[derive(Clone, Debug, Default)]
pub struct Pose {
    /// False until the game has placed the player; ticks then hold the server position.
    pub active: bool,
    pub feet: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub flags: i32,
    pub ducking: f32,
    pub buttons: i32,
    /// Server corrections the game has applied to its prediction.
    pub corrections: u64,
}

/// What the session reports back for the HUD and logs.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub joined: bool,
    pub ticks: u64,
    pub corrections: u64,
    pub sleeping: bool,
    /// The position the last tick carried.
    pub sent: [f32; 3],
    pub ended: Option<String>,
}

#[derive(Clone)]
pub struct LiveLink {
    pub pose: Arc<Mutex<Pose>>,
    pub status: Arc<Mutex<Status>>,
    actions: Sender<Action>,
}

impl LiveLink {
    /// Queues an action for the session's next tick (a closed session drops it).
    pub fn act(&self, a: Action) {
        _ = self.actions.send(a);
    }

    pub fn set_pose(&self, pose: Pose) {
        *self.pose.lock().unwrap_or_else(PoisonError::into_inner) = pose;
    }

    pub fn status(&self) -> Status {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn make_auth(o: &LiveOptions) -> rsf_client::Result<Box<dyn Auth>> {
    match o.auth.as_str() {
        "steam" => Ok(Box::new(rsf_client::auth::SteamAuth::init()?)),
        "dev" => Ok(Box::new(DevAuth {
            userid: DEV_USERID,
            username: o.name.clone(),
        })),
        other => Err(rsf_client::ClientError::Auth(format!(
            "unknown auth source {other} (want steam or dev)"
        ))),
    }
}

/// Resolves the target (refusing non-loopback) and starts the client thread.
pub fn spawn_live_thread(o: LiveOptions) -> io::Result<(Receiver<Packet>, LiveLink)> {
    let server = resolve_target(&o.target).map_err(io::Error::other)?;
    let (tx, rx) = unbounded();
    let (actions_tx, actions_rx) = unbounded();
    let link = LiveLink {
        pose: Arc::default(),
        status: Arc::default(),
        actions: actions_tx,
    };
    let session_link = link.clone();
    std::thread::Builder::new()
        .name("rsf-live".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => return error!("tokio runtime: {e}"),
            };
            let result = rt.block_on(run_session(server, &o, tx, actions_rx, &session_link));
            let ended = match result {
                Ok(()) => "disconnected".to_string(),
                Err(e) => {
                    error!("live session: {e}");
                    e.to_string()
                }
            };
            session_link
                .status
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .ended = Some(ended);
        })?;
    Ok((rx, link))
}

async fn run_session(
    server: std::net::SocketAddr,
    o: &LiveOptions,
    tx: Sender<Packet>,
    actions: Receiver<Action>,
    link: &LiveLink,
) -> rsf_client::Result<()> {
    let (tap, mut tapped) = tokio::sync::mpsc::unbounded_channel();
    let forward_to = tx.clone();
    tokio::spawn(async move {
        while let Some(p) = tapped.recv().await {
            if forward_to.send(p).is_err() {
                break;
            }
        }
    });
    let opts = ClientOptions {
        packet_tap: Some(tap),
        ..ClientOptions::default()
    };
    let mut client = Client::join(server, make_auth(o)?, opts).await?;
    info!("joined {server}");
    link.status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .joined = true;
    client.wake(Duration::from_secs(5)).await?;
    let mut n = 0u64;
    // A closed window drops the packet receiver, which ends the session.
    client
        .drive_with(|c| {
            n += 1;
            if tx.send(Packet::Tick(Vec::new())).is_err() {
                return None;
            }
            // Inside the tick closure: an Attack's PlayerAttack follows the tick carrying its
            // FIRE_PRIMARY.
            for a in actions.try_iter() {
                if let Err(e) = c.act(a.clone()) {
                    warn!("{a:?}: {e}");
                }
            }
            Some(next_tick(c, link, n))
        })
        .await?;
    client.disconnect().await?;
    Ok(())
}

/// Fills the mover for tick `n` from the game's pose (or the server's position while asleep or
/// unsynchronised) and returns the buttons.
fn next_tick(c: &mut Client, link: &LiveLink, n: u64) -> i32 {
    let pose = link
        .pose
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let corrections = c.corrections();
    let sleeping = c.own_sleeping();
    let server_pos = c.cache.own_player().map(|p| p.pos.clone());
    let Some(m) = c.mover_mut() else { return 0 };
    let buttons = if sleeping {
        if let Some(p) = server_pos {
            m.pos = p;
        }
        m.flags = ON_GROUND;
        m.ducking = 0.0;
        if n.is_multiple_of(2) {
            buttons::JUMP
        } else {
            0
        }
    } else if pose.active && pose.corrections == corrections {
        let [x, y, z] = pose.feet;
        m.pos = Vector3 { x, y, z };
        m.yaw = pose.yaw;
        m.pitch = pose.pitch;
        m.flags = pose.flags;
        m.ducking = pose.ducking;
        pose.buttons
    } else {
        0
    };
    let sent = [m.pos.x, m.pos.y, m.pos.z];
    let ticks = m.ticks_sent() + 1;
    let mut st = link.status.lock().unwrap_or_else(PoisonError::into_inner);
    st.ticks = ticks;
    st.corrections = corrections;
    st.sleeping = sleeping;
    st.sent = sent;
    buttons
}
