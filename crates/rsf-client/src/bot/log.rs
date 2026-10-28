//! `bot.jsonl`: one line per intent (time, bot, action, args, the outcome seen), plus the
//! action × outcome histogram printed at the end of a run.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use serde::Serialize;
use serde_json::Value;

use super::observe::Outcome;
use crate::error::{ClientError, Result};

#[derive(Serialize)]
struct Line<'a> {
    t: f64,
    bot: usize,
    /// `rpc`, `console`, `template`, `setup` or `move`.
    kind: &'a str,
    /// The surface key (`Type.Name`, a console command) or the template/step name.
    action: &'a str,
    #[serde(skip_serializing_if = "Value::is_null")]
    args: &'a Value,
    outcome: &'a str,
    detail: &'a Outcome,
}

pub struct IntentLog {
    out: Option<BufWriter<File>>,
    start: Instant,
    pub histogram: BTreeMap<(String, String), u32>,
    pub by_outcome: BTreeMap<String, u32>,
}

pub type SharedLog = Rc<RefCell<IntentLog>>;

impl IntentLog {
    pub fn open(dir: Option<&Path>) -> Result<SharedLog> {
        let out = match dir {
            Some(d) => {
                std::fs::create_dir_all(d)
                    .map_err(|e| ClientError::Protocol(format!("{}: {e}", d.display())))?;
                let f = File::create(d.join("bot.jsonl"))
                    .map_err(|e| ClientError::Protocol(format!("bot.jsonl: {e}")))?;
                Some(BufWriter::new(f))
            }
            None => None,
        };
        Ok(Rc::new(RefCell::new(Self {
            out,
            start: Instant::now(),
            histogram: BTreeMap::new(),
            by_outcome: BTreeMap::new(),
        })))
    }

    pub fn record(&mut self, bot: usize, kind: &str, action: &str, args: &Value, o: &Outcome) {
        let outcome = o.label();
        *self
            .histogram
            .entry((format!("{kind}:{action}"), outcome.to_owned()))
            .or_default() += 1;
        *self.by_outcome.entry(outcome.to_owned()).or_default() += 1;
        tracing::info!(bot, kind, action, %args, outcome, "intent");
        let line = Line {
            t: self.start.elapsed().as_secs_f64(),
            bot,
            kind,
            action,
            args,
            outcome,
            detail: o,
        };
        if let Some(w) = &mut self.out
            && let Ok(s) = serde_json::to_string(&line)
        {
            // A full disk loses log lines, not the session.
            _ = writeln!(w, "{s}");
        }
    }

    pub fn flush(&mut self) {
        if let Some(w) = &mut self.out {
            _ = w.flush();
        }
    }

    /// `action  outcome  n` rows, then totals per outcome.
    pub fn summary(&self) -> String {
        let mut s = String::from("action                                            outcome      n\n");
        for ((a, o), n) in &self.histogram {
            s += &format!("{a:<50}{o:<12}{n:>4}\n");
        }
        s += "\nby outcome:";
        for (o, n) in &self.by_outcome {
            s += &format!(" {o}={n}");
        }
        s
    }
}
