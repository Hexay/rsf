//! The controller interpreter: parameters, one [`LayerRun`] per layer, `step(dt)`, script-side
//! `play`/`cross_fade`, and the weighted clip samples a frame blends.

use super::blend::{self, Leaf};
use super::graph::Graph;
use super::machine::{LayerRun, Playing};
use super::params::Params;
use std::sync::Arc;

/// One clip to sample this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub layer: usize,
    /// Index into the controller's clips.
    pub clip: u32,
    /// Seconds into the clip, unwrapped (`Clip::time_at` wraps or holds it).
    pub time: f32,
    /// Final weight after cross-fades, blend trees and layer weights.
    pub weight: f32,
}

#[derive(Debug, Clone)]
pub struct Animator {
    pub graph: Arc<Graph>,
    pub params: Params,
    /// `Animator.speed`.
    pub speed: f32,
    layers: Vec<LayerRun>,
    leaves: Vec<Leaf>,
}

impl Animator {
    /// Every layer in its default state at normalized time 0.
    pub fn new(graph: Arc<Graph>) -> Self {
        let layers = graph
            .layers
            .iter()
            .map(|l| LayerRun::new(l.machine.default_state as usize))
            .collect();
        Self {
            params: Params::new(&graph.params),
            graph,
            speed: 1.0,
            layers,
            leaves: Vec::new(),
        }
    }

    /// Seconds one normalized cycle of `state` lasts at the current parameters.
    pub fn state_length(&mut self, layer: usize, state: usize) -> f32 {
        match self.graph.tree(layer, state) {
            Some(tree) => {
                blend::leaves(tree, &self.params, &mut self.leaves);
                blend::cycle_length(&self.leaves, &self.graph.clip_lengths)
            }
            None => 0.0,
        }
    }

    /// Normalized time per second for `state`: speed (x its speed parameter) / cycle length.
    fn rate(&mut self, layer: usize, state: usize) -> f32 {
        let s = self.graph.state(layer, state);
        let mut speed = s.speed * self.speed;
        if s.speed_param != 0 {
            speed *= self.params.float(s.speed_param);
        }
        let len = self.state_length(layer, state);
        if len > 0.0 { speed / len } else { 0.0 }
    }

    pub fn step(&mut self, dt: f32) {
        for layer in 0..self.layers.len() {
            let states: Vec<usize> = self.layers[layer].advancing().collect();
            let rates: Vec<(usize, f32)> = states.into_iter().map(|s| (s, self.rate(layer, s))).collect();
            let rate = |s: usize| rates.iter().find(|r| r.0 == s).map_or(0.0, |r| r.1);
            let moved = self.layers[layer].advance(dt, &rate);
            let times = |s: usize| moved.iter().rev().find(|m| m.0 == s).map(|m| (m.1, m.2));
            let Some((from, i)) = self.layers[layer].pick(&self.graph, layer, &self.params, &times)
            else {
                continue;
            };
            let graph = self.graph.clone();
            let sm = &graph.layers[layer].machine;
            let t = match from {
                usize::MAX => &sm.any_state_transitions[i],
                s => &sm.states[s].transitions[i],
            };
            self.params.consume_triggers(&t.conditions);
            let Some(to) = Some(t.destination as usize).filter(|&d| d < sm.states.len()) else {
                // TODO: selector (sub-state machine entry/exit) destinations; no animal uses them.
                continue;
            };
            let seconds = if t.has_fixed_duration {
                t.duration
            } else {
                let src = if from == usize::MAX { to } else { from };
                t.duration * self.state_length(layer, src)
            };
            let rule = (from != usize::MAX)
                .then_some((t.interruption_source, t.ordered_interruption, from, i));
            self.layers[layer].start(Playing { state: to, time: t.offset }, seconds, rule);
        }
    }

    /// `Animator.Play`: jump to `state` at `normalized` (None: from 0, unless already there).
    pub fn play(&mut self, layer: usize, state: usize, normalized: Option<f32>) {
        let run = &mut self.layers[layer];
        let keep = run.target().filter(|p| p.state == state && normalized.is_none());
        let time = keep.map_or(normalized.unwrap_or(0.0), |p| p.time);
        run.start(Playing { state, time }, 0.0, None);
    }

    /// `Animator.CrossFade` (`fixed` = `CrossFadeInFixedTime`): `duration` in seconds when
    /// fixed, else in cycles of the current state; `offset` is the destination's start time.
    pub fn cross_fade(&mut self, layer: usize, state: usize, duration: f32, offset: f32, fixed: bool) {
        let seconds = if fixed {
            duration
        } else {
            let from = self.layers[layer].target().map_or(state, |p| p.state);
            duration * self.state_length(layer, from)
        };
        self.layers[layer].start(Playing { state, time: offset }, seconds, None);
    }

    /// The state the layer is in or fading to, and its normalized time.
    pub fn current(&self, layer: usize) -> Option<Playing> {
        self.layers.get(layer)?.target()
    }

    pub fn in_transition(&self, layer: usize) -> bool {
        self.layers.get(layer).is_some_and(LayerRun::in_transition)
    }

    /// Every clip to sample this frame. Layers above 0 override what is below them by their
    /// default weight (no masks, no additive blending: animals have one layer).
    pub fn samples(&mut self, out: &mut Vec<Sample>) {
        out.clear();
        let mut held = Vec::new();
        for layer in 0..self.layers.len() {
            let w = if layer == 0 { 1.0 } else { self.graph.layers[layer].default_weight };
            if w <= 0.0 {
                continue;
            }
            out.iter_mut().for_each(|s| s.weight *= 1.0 - w);
            self.layers[layer].contributions(&mut held);
            for &(p, cw) in &held {
                let Some(tree) = self.graph.tree(layer, p.state) else { continue };
                blend::leaves(tree, &self.params, &mut self.leaves);
                for l in &self.leaves {
                    let len = self.graph.clip_lengths.get(l.clip as usize).copied().unwrap_or(0.0);
                    out.push(Sample { layer, clip: l.clip, time: p.time * len, weight: w * cw * l.weight });
                }
            }
        }
    }
}
