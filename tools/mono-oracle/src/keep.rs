//! Vanilla on one `synth` input, and which inputs become a vector (docs/oracle/BATCH.md § Inputs).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_vectors::Vector;
use rsf_vectors::tier::{Corpus, Origin, Tier};
use serde_json::{Value, json};

use crate::vfuzz::{quiet_float_args, synth};
use crate::vport::{MonoPort, Replay};

/// No-op inputs kept per fn for their default return (`false`, 0): a port that always returns the other value
/// must fail one (docs/oracle/BATCH.md § Proven).
const KEEP_DEFAULTS: usize = 16;

#[derive(Default)]
pub struct Sum {
    pub trusted: usize,
    pub inputs: usize,
    noop: usize,
    threw: usize,
    pub untrusted: usize,
    dup: usize,
    /// Of `inputs`, the no-ops kept: every unchanged recording, and `KEEP_DEFAULTS` for their default return.
    pub defaults: usize,
    /// Inputs from the widen pass (widen.rs), when the in-range ones were all no-ops.
    pub widened: usize,
    /// Inputs kept, by tier.
    tiers: BTreeMap<String, usize>,
    /// Fields the fn can read that the old tap lost in some seed (rsf_vectors::tier::lost).
    pub lost: BTreeSet<String>,
    reasons: BTreeMap<String, usize>,
    pub unmodelled: BTreeSet<String>,
    /// Inputs dropped because vanilla's built state wasn't the listed one (faithful.rs), by first field.
    differs: BTreeMap<String, usize>,
    pub gap_log: String,
    /// Fields the current seed itself doesn't reproduce.
    pub stale: BTreeSet<String>,
}

impl Sum {
    pub fn why(&mut self, r: &str) {
        *self.reasons.entry(r.chars().take(100).collect()).or_default() += 1;
    }

    pub fn json(&self, key: &str, seeds: usize, secs: f64) -> Value {
        json!({
            "key": key, "seeds": seeds, "trusted": self.trusted, "untrusted": self.untrusted, "inputs": self.inputs,
            "noop": self.noop, "defaults": self.defaults, "threw": self.threw, "dup": self.dup, "widened": self.widened, "tiers": self.tiers,
            "lost": self.lost, "differs": self.differs, "reasons": self.reasons, "unmodelled": self.unmodelled, "secs": secs,
        })
    }
}

/// One fn's kept vectors.
pub struct Keep<'a> {
    pub oracle: &'a MonoPort<'a>,
    pub corpus: &'a Corpus,
    pub s: Sum,
    pub out: String,
    seen: HashSet<String>,
    /// No-ops kept that aren't an unchanged recording.
    extra: usize,
}

/// Nothing vanilla changed and a default (or no) return: no port check can prove anything on it.
fn noop(s: &Vector) -> bool {
    s.post.nodes.is_empty() && s.post.s.is_empty() && s.post.rng == s.pre.rng && s.ret.as_ref().is_none_or(rsf_vectors::paired::default)
}

impl<'a> Keep<'a> {
    pub fn new(oracle: &'a MonoPort<'a>, corpus: &'a Corpus) -> Self {
        Keep { oracle, corpus, s: Sum::default(), out: String::new(), seen: HashSet::new(), extra: 0 }
    }

    /// Appends vanilla's vector for `mv` unless it is a duplicate, a throw, a state vanilla didn't hold or a no-op.
    /// `recorded`: `mv` is a capture's own state, always kept, since a proof needs it to match too.
    pub fn input(&mut self, mut mv: Vector, src: String, recorded: bool) -> Result<(), String> {
        let s = &mut self.s;
        quiet_float_args(&mut mv.args);
        mv.src = src;
        if !self.seen.insert(serde_json::to_string(&(&mv.pre, &mv.args)).unwrap_or_default()) {
            s.dup += 1;
            return Ok(());
        }
        let Replay { before, after, gaps, stand_ins } = match self.oracle.replay(&mv) {
            Ok(r) => r,
            Err(e) => {
                s.threw += 1;
                s.why(&e);
                return Ok(());
            }
        };
        if let Some(field) = crate::faithful::settle(&mut mv, gaps, &s.stale, &mut s.gap_log) {
            *s.differs.entry(field).or_default() += 1;
            return Ok(());
        }
        let mut v = synth(&mv, &before, &after);
        let nothing = noop(&v);
        s.noop += usize::from(nothing);
        // Gotcha: value.rs encodes an object it can't represent as null, so a null return isn't evidence
        if nothing && !recorded && (self.extra >= KEEP_DEFAULTS || v.ret.as_ref().is_none_or(Value::is_null)) {
            return Ok(());
        }
        for (field, path) in &stand_ins {
            s.gap_log.push_str(&format!("{}\t{field}\tStandIn\t{}\t\t\n", mv.src, crate::faithful::read(&mv, field, path)));
        }
        if !stand_ins.is_empty() && crate::standins::read(self.oracle, &mv, &v) {
            s.gap_log.push_str(&format!("{}\tstand-in\tStandInRead\tyes\t\t\n", mv.src));
            if !crate::faithful::only_logs() {
                *s.differs.entry("a stand-in's fields".into()).or_default() += 1;
                return Ok(());
            }
        }
        if nothing {
            s.defaults += 1;
            self.extra += usize::from(!recorded);
        }
        let lost = rsf_vectors::tier::lost(&mv).len();
        let tier = if recorded && lost == 0 { Tier { origin: Origin::Recorded, differs: 0, stood: false } } else { self.corpus.judge(&mv)? };
        let tier = Tier { stood: !stand_ins.is_empty(), ..tier };
        *s.tiers.entry(format!("{:?}", tier.origin)).or_default() += 1;
        v.judged = Some(tier);
        s.inputs += 1;
        self.out.push_str(&serde_json::to_string(&v).unwrap_or_default());
        self.out.push('\n');
        Ok(())
    }
}
