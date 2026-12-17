//! `/// port:` fn coverage tooling (docs/net/replay/REGRESS.md § Selective gate) and the pins ratchet
//! (§ Pins ratchet). Run at the repo top.
//!
//! ```text
//! porttags lint [--fix] [--base REV]             every non-const port fn of rsf-server carries #[hit];
//!                                                new ones vanilla calls have vectors (vectors.rs);
//!                                                lists every `/// port:` tag rsre can't resolve to one
//!                                                method (a bare type, a bad hint), fails on new lines
//!                                                (ledger.rs; runs `task port:ledger`)
//! porttags select [--base REV] [--head REV] [-v] [--vectors STATUS] [--strict] [--coverage DIR] [--targeted]
//!                                                regress entries the diff merge-base(REV, head)..head can move;
//!                                                --strict: port fn bodies only, else ALL (select.rs);
//!                                                --targeted: on ALL, still the coverage picks (an agent's A/B)
//! porttags changed [--base REV] [--head REV]     port tags the diff can change, or `ALL <why>` (select's
//!                                                rules; the oracle batch's rerun set)
//! porttags pins [--base REV]                     pinned vanilla methods: no unjustified additions since merge-base
//! porttags fix-multi                             one method per `/// port:` line (tagline.rs)
//! porttags progress [--rev REV] [--since WHEN] [--step HOURS] [--merges] [--top N] [--systems]
//!                   [--coverage FILE|DIR|RUN] [--status F] [--emit-status F]
//!                                                census covered/verified over time, per-merge yield;
//!                                                verified = all-pass proving vectors, or oracle-proven
//!                                                with no failing vector, from status files, not reruns
//!                                                (passing.rs), and the funnel to it (funnel.rs);
//!                                                --systems: per-system table at REV (progress.rs);
//!                                                coverage hits of `shared` tags don't verify;
//!                                                --coverage: the regress run whose hits verify (a
//!                                                coverage.json, every one under DIR, or RUN =
//!                                                last-<wt>-<pid> across out/regress/*/); default
//!                                                REV's newest merge wave, else every
//!                                                out/regress/*/coverage.json + a warning (coverage.rs)
//! porttags shared [--rev REV]                    fns whose coverage hit is no proof: ≥2 port tags, or a
//!                                                kind/class match after the hit; file:line, tags, the
//!                                                recorded and suspect tags (shared.rs). Default: working tree
//! porttags dupes [--rev REV]                     methods tagged at ≥2 sites (overload hints dropped):
//!                                                each site's file:line and whether its fn is called (dupes.rs)
//! porttags fn-at [--rev REV]                     stdin file:line → file::fn (fnat.rs)
//! porttags unported [--rev REV] [--top N] [--md] census methods no tag covers, minus
//!                                                data/census/unobservable.txt, by calls (census.rs)
//! porttags unvectored [--rev REV] [--coverage …] wired (coverage-hit) covered census methods with no
//!                                                vector file, by calls: passive capture's fn list
//! porttags unverified --status FILE [--rev REV] [--emit-args]  covered census methods not
//!                                                vector-passing in a tests/vectors.rs status
//!                                                (unverified.rs): the emit set
//! porttags fnlocal [--base REV] [--status F [--baseline B]]  fn-local diff? changed port tags (+ proof), or STOPs
//!                                                (fnlocal.rs, fnproof.rs; ship --vector)
//! porttags board show RUN | compare OLD NEW      what blocks the most fns now, per vector run; driven by
//!                                                tools/board.py (docs/net/BOARD.md)
//! porttags covered                               covered census methods: name, tag, site, calls, systems (covered.rs)
//! porttags reach [--run NAME] [--extra DIR]… [--out DIR]  port fns any recording reaches (reach.rs)
//! ```
//! `select` prints `ALL` or the entry names; without `--head` it diffs the working tree (untracked
//! files included). `--base` defaults to origin/master.

mod board;
mod census;
mod comments;
mod coverage;
mod covered;
mod deps;
mod diff;
mod dupes;
mod entries;
mod fnat;
mod fnlocal;
mod fnproof;
mod fns;
mod funnel;
mod gated;
mod graph;
mod io;
mod judged;
#[cfg(test)]
mod judged_tests;
mod ledger;
mod lint;
mod passing;
#[cfg(test)]
mod pin_tests;
mod pin_sections;
mod pins;
mod reach;
mod progress;
#[cfg(test)]
mod save_writes_tests;
mod select;
mod shared;
#[cfg(test)]
mod shared_tests;
mod sources;
mod tagline;
#[cfg(test)]
mod tagline_tests;
mod vectors;
mod verified;
#[cfg(test)]
mod tests;
mod unity;
mod unverified;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).map(String::as_str);
    let base = val("--base").unwrap_or("origin/master");
    let res = match args.first().map(String::as_str) {
        Some("lint") => lint::lint(has("--fix"), base),
        Some("select") => select::select(&select::Opts {
            base,
            head: val("--head"),
            verbose: has("-v"),
            vectors: val("--vectors"),
            strict: has("--strict"),
            coverage: val("--coverage"),
            targeted: has("--targeted"),
        }),
        Some("board") => board::board(&args[1..]),
        Some("changed") =>select::changed(base, val("--head")),
        Some("pins") => pins::pins(base),
        Some("fix-multi") => tagline::fix_multi(),
        Some("shared") => shared::shared(val("--rev")),
        Some("dupes") => dupes::dupes(val("--rev")),
        Some("fn-at") => fnat::fn_at(val("--rev")),
        Some("unported") => census::unported(
            val("--rev").unwrap_or("origin/master"),
            val("--top").and_then(|s| s.parse().ok()).unwrap_or(200),
            has("--md"),
        ),
        Some("fnlocal") => fnlocal::fnlocal(base, val("--status"), val("--baseline")),
        Some("covered") => covered::covered(),
        Some("reach") => {
            let extras: Vec<&str> =
                args.windows(2).filter(|w| w[0] == "--extra").map(|w| w[1].as_str()).collect();
            reach::reach(val("--run"), &extras, val("--out").unwrap_or("out/coverage"))
        }
        Some("unvectored") => census::unvectored(val("--rev").unwrap_or("origin/master"), val("--coverage")),
        Some("unverified") => match val("--status") {
            Some(s) => unverified::unverified(val("--rev").unwrap_or("origin/master"), s, has("--emit-args")),
            None => Err("porttags unverified: --status <tests/vectors.rs status json> required".into()),
        },
        Some("progress") => progress::progress(&progress::Opts {
            rev: val("--rev").unwrap_or("origin/master"),
            since: val("--since").unwrap_or("14 days ago"),
            step_h: val("--step").and_then(|s| s.parse().ok()).unwrap_or(24),
            merges: has("--merges"),
            top: val("--top").and_then(|s| s.parse().ok()).unwrap_or(12),
            systems: has("--systems"),
            coverage: val("--coverage"),
            status: val("--status"),
            emit_status: val("--emit-status"),
            history: val("--history"),
        }),
        _ => Err("usage: porttags lint [--fix] [--base REV] | select [--base REV] [--head REV] [-v] [--vectors STATUS] [--strict] [--coverage DIR] [--targeted] | pins [--base REV] | fix-multi | shared [--rev REV] | dupes [--rev REV] | fn-at [--rev REV] | progress [--rev REV] [--since WHEN] [--step HOURS] [--merges] [--top N] [--systems] [--coverage FILE|DIR|RUN] [--status F] [--emit-status F] [--history FILE] | unported [--rev REV] [--top N] [--md] | unvectored [--rev REV] [--coverage FILE|DIR|RUN] | unverified --status FILE [--rev REV] [--emit-args] | reach [--run NAME] [--extra DIR]… [--out DIR]".into()),
    };
    match res {
        Ok(c) => ExitCode::from(c),
        Err(e) => {
            eprintln!("porttags: {e}");
            ExitCode::from(2)
        }
    }
}
