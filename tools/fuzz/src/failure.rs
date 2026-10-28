//! What counts as a failure, and its signature (the grouping key and `out/fuzz/<sig>/`).

use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    Panic { msg: String, at: String },
    Slow { ms: u128, op: String },
    Invariant { what: String, detail: String },
    KickOnValid { reason: String },
    Growth { what: String, detail: String },
}

impl Failure {
    pub fn signature(&self) -> String {
        let raw = match self {
            Failure::Panic { at, .. } => format!("panic-{at}"),
            Failure::Slow { op, .. } => format!("slow-{op}"),
            Failure::Invariant { what, .. } => format!("invariant-{what}"),
            Failure::KickOnValid { reason } => format!("kick-{}", strip_digits(reason)),
            Failure::Growth { what, .. } => format!("growth-{what}"),
        };
        slug(&raw)
    }

    pub fn detail(&self) -> String {
        match self {
            Failure::Panic { msg, at } => format!("panic at {at}: {msg}"),
            Failure::Slow { ms, op } => format!("step took {ms} ms during {op}"),
            Failure::Invariant { what, detail } => format!("invariant {what}: {detail}"),
            Failure::KickOnValid { reason } => format!("kicked for a valid packet: {reason}"),
            Failure::Growth { what, detail } => format!("unbounded growth of {what}: {detail}"),
        }
    }
}

fn strip_digits(s: &str) -> String {
    s.chars().filter(|c| !c.is_ascii_digit()).collect()
}

/// Lowercase, `[a-z0-9-]`, at most 80 chars: a directory name.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(80).collect()
}

static LAST_PANIC: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Records each panic's message and `file:line` instead of printing it.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info.location().map_or_else(String::new, |l| {
            let file = l.file().replace('\\', "/");
            let short = file.rsplit("/src/").next().unwrap_or(&file).to_owned();
            format!("{short}:{}", l.line())
        });
        if std::env::var_os("FUZZ_TRACE").is_some() {
            eprintln!("panic at {at}: {msg}\n{}", std::backtrace::Backtrace::force_capture());
        }
        if let Ok(mut g) = LAST_PANIC.lock() {
            *g = Some((msg, at));
        }
    }));
}

pub fn take_panic() -> Failure {
    let (msg, at) = LAST_PANIC
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .unwrap_or_else(|| ("<no message>".into(), "unknown".into()));
    Failure::Panic { msg, at }
}
