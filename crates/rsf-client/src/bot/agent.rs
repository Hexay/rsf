//! One bot: its connection (re-joined after a kick or a sleeper break), its RNG stream, and the
//! primitives every action is built from — observe an intent, walk, teleport, face.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rsf_net::{Packet, Vector3};
use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tracing::info;

use super::observe::{Outcome, Watch, drain};
use super::rng::Rng;
use super::shared::{Board, Shared};
use super::view::View;
use crate::auth::{Auth, DevAuth, LoopbackAuth};
use crate::client::{Client, ClientOptions};
use crate::error::{ClientError, Result};

#[path = "agent_walk.rs"]
mod walk;

pub struct Bot {
    pub idx: usize,
    pub sh: Rc<Shared>,
    pub rng: Rng,
    pub userid: u64,
    /// What the last script step lacked (script_need.rs `strict`).
    pub missed: Option<String>,
    /// How near a script step walks up to its target (`stand <m>`).
    pub stand: f32,
    client: Option<Client>,
    rx: Option<UnboundedReceiver<Packet>>,
}

/// An intent's answer is complete once related packets stop for this long (loopback: vanilla
/// answers within a frame or two)…
const QUIET: Duration = Duration::from_millis(150);
/// …or when none came at all in this long (a silent handler, a rejected call).
const SILENT: Duration = Duration::from_millis(300);
/// Longer approaches teleport instead ([`Bot::go_to`]), m.
const MAX_WALK: f32 = 8.0;
/// How far a walk keeps from an obstacle's origin, m.
const CLEARANCE: f32 = 1.2;
/// Classes a player walks through or over.
const PASSABLE: [&str; 5] = ["CollectibleEntity", "DroppedItem", "DroppedItemContainer", "WorldItem", "BaseCorpse"];

fn not_connected() -> ClientError {
    ClientError::Protocol("bot not connected".into())
}

impl Bot {
    pub fn new(idx: usize, sh: Rc<Shared>) -> Self {
        let rng = Rng::for_bot(sh.cfg.seed, idx);
        Self {
            idx,
            userid: LoopbackAuth::BASE_ID + sh.cfg.id_base + idx as u64,
            sh,
            rng,
            missed: None,
            stand: super::script_ent::STAND,
            client: None,
            rx: None,
        }
    }

    fn auth(&self) -> Result<Box<dyn Auth>> {
        let username = format!("rsfbot{}", self.userid - LoopbackAuth::BASE_ID);
        match self.sh.cfg.auth.as_str() {
            "dev" => Ok(Box::new(DevAuth { userid: self.userid, username })),
            "loopback" => Ok(Box::new(LoopbackAuth { userid: self.userid, username })),
            #[cfg(feature = "steam")]
            "steam" => Ok(Box::new(crate::auth::SteamAuth::init()?)),
            other => Err(ClientError::Auth(format!("unknown bot auth {other}"))),
        }
    }

    pub fn connected(&self) -> bool {
        self.client.is_some()
    }

    /// This bot's group blackboard.
    pub fn board(&self) -> &RefCell<Board> {
        self.sh.board_of(self.idx)
    }

    /// Joins (in its turn: see [`Shared::join_slot`]) and wakes up.
    pub async fn connect(&mut self) -> Result<()> {
        self.sh.join_slot().await;
        let (tx, rx) = unbounded_channel();
        let mut opts = ClientOptions {
            packet_tap: Some(tx),
            ..ClientOptions::default()
        };
        opts.join.god = self.sh.cfg.god;
        let mut client = Client::join(self.sh.cfg.server, self.auth()?, opts).await?;
        self.userid = client.cache.own_userid();
        client.wake(Duration::from_secs(5)).await?;
        info!(bot = self.idx, userid = self.userid, "bot in game");
        self.board().borrow_mut().userids.insert(self.idx, self.userid);
        self.client = Some(client);
        self.rx = Some(rx);
        Ok(())
    }

    /// A graceful leave (the player stays as a sleeper).
    pub async fn disconnect(&mut self) -> Result<()> {
        self.rx = None;
        match self.client.take() {
            Some(c) => c.disconnect().await.map(|_| ()),
            None => Ok(()),
        }
    }

    pub fn client(&mut self) -> Result<&mut Client> {
        self.client.as_mut().ok_or_else(not_connected)
    }

    pub fn view(&self) -> View {
        self.client.as_ref().map(View::of).unwrap_or_default()
    }

    /// Keeps ticking for `ms`; a kick drops the connection.
    pub async fn idle(&mut self, ms: u64) -> Result<()> {
        self.hold_buttons(0, ms).await
    }

    /// Keeps ticking for `ms` with `buttons` held; a kick drops the connection.
    pub async fn hold_buttons(&mut self, buttons: i32, ms: u64) -> Result<()> {
        let r = self.client()?.hold_buttons(buttons, Duration::from_millis(ms)).await;
        self.on_result(r)
    }

    fn on_result<T>(&mut self, r: Result<T>) -> Result<T> {
        if matches!(r, Err(ClientError::Kicked(_) | ClientError::Transport(_))) {
            self.client = None;
            self.rx = None;
        }
        r
    }

    /// Keeps ticking until the server has answered: related packets ([`Watch`]) went quiet for
    /// [`QUIET`], or none came for [`SILENT`]; never past `cap_ms`. Returns what arrived.
    async fn settle(&mut self, cap_ms: u64, watch: &Watch) -> (Result<()>, Vec<Packet>) {
        let mut got = Vec::new();
        let sh = self.sh.clone();
        let (Some(c), Some(rx)) = (self.client.as_mut(), self.rx.as_mut()) else {
            return (Err(not_connected()), got);
        };
        let start = Instant::now();
        let cap = Duration::from_millis(cap_ms);
        let mut last: Option<Instant> = None;
        let r = c
            .drive(|_, _| {
                while let Ok(p) = rx.try_recv() {
                    if watch.related(&p, &sh.truth) {
                        last = Some(Instant::now());
                    }
                    got.push(p);
                }
                let now = Instant::now();
                let done = now - start >= cap
                    || match last {
                        Some(t) => now - t >= QUIET,
                        None => now - start >= SILENT,
                    };
                (!done).then_some((0, 0.0))
            })
            .await;
        (self.on_result(r), got)
    }

    /// Sends one intent with `send`, waits for the server's answer (at most `cap_ms`), and logs
    /// what came back.
    pub async fn intent(
        &mut self,
        kind: &str,
        action: &str,
        args: Value,
        target: u64,
        cap_ms: u64,
        send: impl FnOnce(&mut Client) -> Result<()>,
    ) -> Result<Outcome> {
        if let Some(rx) = &mut self.rx {
            while rx.try_recv().is_ok() {}
        }
        let before = self.view();
        let watch = Watch::new(&before, target);
        let sent = send(self.client()?);
        let (settled, packets) = match sent {
            Ok(()) => self.settle(cap_ms, &watch).await,
            Err(e) => (Err(e), Vec::new()),
        };
        let after = self.view();
        let mut o = drain(packets, &self.sh.truth, &before, &after, target);
        match &settled {
            Err(ClientError::Kicked(r)) => o.kicked = Some(r.clone()),
            Err(e) => o.error = Some(e.to_string()),
            Ok(()) => {}
        }
        self.sh.exercised(action);
        self.sh.log.borrow_mut().record(self.idx, kind, action, &args, &o);
        settled.map(|()| o)
    }

    /// Puts the mover where the server's latest snapshot of us is (after a respawn).
    pub fn resync(&mut self) -> Result<()> {
        let c = self.client()?;
        let pos = c.cache.own_player().map(|e| e.pos.clone());
        if let (Some(pos), Some(m)) = (pos, c.mover_mut()) {
            m.pos = pos;
        }
        Ok(())
    }

    pub async fn wake(&mut self) -> Result<()> {
        let r = self.client()?.wake(Duration::from_secs(5)).await;
        self.on_result(r)
    }

    /// Logs a line without sending anything (a template's start, a skipped step).
    pub fn note(&self, kind: &str, action: &str, args: Value, o: &Outcome) {
        self.sh.log.borrow_mut().record(self.idx, kind, action, &args, o);
    }

    pub fn face(&mut self, at: &Vector3) -> Result<()> {
        let m = self.client()?.mover_mut().ok_or_else(not_connected)?;
        m.look_at(at);
        Ok(())
    }
}
