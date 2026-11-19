# Iteration speed, 2026-11-19

Reports: `agents.md` (line-agent timelines, 11-18..19), `orchestrator.md` (fleet waits, merge loop,
batch sizing), `throughput.md` (ports/agent-hour, remaining surface, verification mix, strategy).
Every number regenerates from the `agents-*`, `orch-*`, `tp-*` scripts here.

## Headline

Agents wait ~72% of wall time and port ~11%. Porting rate fell from 6.9 tags/agent-h (11-11..13,
engine-free crates under vectors) to 3.0 (11-14..19, fix lines over replay/regress). 70% of tags,
including all rsf-server ports, are checked only end to end.

## Ranked changes

| # | change | where | saves | cost |
|---|---|---|---|---|
| 1 | Merge marker only during build/test-build/clippy, not the whole wave (or keep 1 agent slot during regress) | `tools/merge-wave.sh` marker + trap, `tools/locked.sh` `pending` | 15–30 agent-h/day | hours |
| 2 | `porttags select` stops falling back to all entries (`clocks/pins.rs`, `bot/script.rs`, `navbuild/check.rs` triggers; 153/153 gates ran everything) | porttags | ~3 agent-h/day; unblocks selective merge regress | hours |
| 3 | Per-function check harness for rsf-server (world from a vector's recorded start state via save/load) + auto-generated probes from `rsre packet` | rsf-vectors, persist | moves rsf-server off the replay-only loop | 3–5 d |
| 4 | Callee-first work queue per system from `rsre packet` (57% of new ports call an unported method) | rsre | fewer approximations/re-ports | 0.5 d |
| 5 | Merge queue without the orchestrator: agents enqueue, a loop merges/pushes/records | merge-wave | 4–5 agent-h/day (32 h parked on "merged") | 1 d |
| 6 | Auto-attribute untouched-entry `+1`/`cause back` wave failures and pass with a generated accept; batches ≤2 until failure rate <0.1 | merge-wave, wave-attrib | 1.5–2 pipeline-h/day | 0.5 d |
| 7 | Let Monitor through bash-guard `poll-loop`; agent-rules line on waiting and no leading `cd` | `~/.claude/hooks/bash-guard.mjs` | ~1.5 agent-h/day + ~0.5B cache tokens | minutes |
| 8 | No master merges into branches without a conflict (219, ~148 s rebuild each) | briefs | 1–2 agent-h/day | — |
| 9 | Move rsf-server `src/tests/` out of the lib (94 s of every edit→test) | rsf-server | ~3 agent-h/day | 1 d |
| 10 | Pins as a ratchet: map all 29 sections to vanilla methods, fail merge on growth; gate on 0 unresolved tags (447 today); longer census | systems.toml, ledger | honest remaining-work count | 1 d |
| 11 | `replay pins` reader, count/field option on `replay probes` | tools/replay | 2–3 agent-h/day | 0.5 d |
| 12 | Fewer handovers (212 area agents since 11-11, ~1.25 active h each); park unwired rsf-ai/rsf-npc brains; budget plugins separately | orchestration | context + re-reads | — |

Not worth it: a C#→Rust translator (control flow already maps 1:1; state access is per-module, typing
is 0.5 h of 247 h; near the no-copy rule). Bigger merge batches at today's ~29% wave failure rate
(1/2/4/8 → 29/26/27/32 min per landed branch).
