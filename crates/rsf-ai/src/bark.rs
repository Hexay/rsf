//! `NpcBarkComponent`'s delayed conversation response. Choosing voicelines
//! (`PlayVoicelineFromCategory`, `PlayConversation`) isn't ported.

/// `NPCVoiceline` by its database `index`.
pub type Voiceline = i32;

pub trait BarkEnv {
    /// `Time.timeAsDouble`.
    fn now(&self) -> f64;
    /// `AI.npcBarksEnabled`.
    fn barks_enabled(&self) -> bool;
    // TODO(exact): NpcBarkManager.CanPlay / OnPlay unported (the host answers them).
    fn can_play(&mut self, v: Voiceline) -> bool;
    fn on_play(&mut self, v: Voiceline);
    /// `ClientRPC(RpcTarget.NetworkGroup("CL_PlayBark"), index)`.
    fn rpc_play_bark(&mut self, v: Voiceline);
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bark {
    pub last_tick: Option<f64>,
    pub time_before_response: f32,
    pub response: Option<Voiceline>,
}

impl Bark {
    /// port: Rust.Ai.Gen2.NpcBarkComponent.get_LastTickTime
    pub fn last_tick_time(&mut self, now: f64) -> f64 {
        *self.last_tick.get_or_insert(now)
    }

    /// port: Rust.Ai.Gen2.NpcBarkComponent.PlayVoiceline
    pub fn play_voiceline(env: &mut impl BarkEnv, v: Voiceline, set_cooldown: bool) -> bool {
        if !env.can_play(v) {
            return false;
        }
        env.rpc_play_bark(v);
        if set_cooldown {
            env.on_play(v);
        }
        true
    }

    /// port: Rust.Ai.Gen2.NpcBarkComponent.PlayConversationResponse
    pub fn play_conversation_response(&mut self, v: Voiceline, delay: f32) {
        self.response = Some(v);
        self.time_before_response = delay;
    }

    /// port: Rust.Ai.Gen2.NpcBarkComponent.Tick
    pub fn tick(&mut self, env: &mut impl BarkEnv) {
        if !env.barks_enabled() {
            return;
        }
        let now = env.now();
        let dt = (now - self.last_tick_time(now)) as f32;
        self.last_tick = Some(now);
        if let Some(v) = self.response {
            self.time_before_response -= dt;
            if self.time_before_response <= 0.0 || self.time_before_response.is_nan() {
                Self::play_voiceline(env, v, false);
                self.time_before_response = 0.0;
                self.response = None;
            }
        }
    }
}
