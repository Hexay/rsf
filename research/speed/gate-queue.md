# Gate queue (12.7 h to 2026-12-02 08:30Z, devbox2)

Sources: out/.locks.log (gate holds: request / got / done), A/B report.txt side timings, out/coord/logs wave logs,
and a 10 s box sampler (CPU busy, MemAvailable, replay children and rustcs; out/gatequeue/box.tsv). The scripts
live in the session scratchpad (locks.py, boxsample.py, boxsum.py).

## Where gate time goes

Gate busy 11.6 of 12.7 h (92%); queue depth mean 1.8, p90 5, max 7.

| class | n | wait h | mean wait s | hold h |
|---|---:|---:|---:|---:|
| full ab-bytes (≥100 entries) | 27 | 19.5 | 2599 | 9.6 |
| small ab-bytes (≤12, `[small n]`) | 10 | 3.3 | 1202 | 0.2 |
| det-twice | 2 | 2.4 | 4268 | 0.0 |
| merge-wave regress (`--update -j 6`) | 9 | 1.2 | 472 | 1.4 |
| other `regress run` | 1 | 0.4 | 1534 | 0.5 |

Small jobs already queue first, but they wait out the running full hold (p50 ~1200 s). 5.7 h of agent
waiting bought 0.2 h of work.

Full A/Bs, 24 reports: A side 3.8 h, B side 4.5 h. A hit out/ab-cache for 749 of 5568 entries (13%).

## Why A sides miss the cache

Since the devbox2 move every wave's `botfarm archive --exe $bin` (merge-wave.sh) has failed with
`target/sim/build: No such file or directory`: `stage_steam_lib` looked only under target/sim/build, but
CARGO_BUILD_BUILD_DIR puts build-script output elsewhere. fix-steamlib fixes it.

- No wave binary was archived. replay-at rebuilt every master in rf-bisect: 9 builds in 12 h, 2.1 h of build
  hold plus 1.4 h heavy.
- Those rebuilds differ byte-wise from the wave binary that `ab-bytes --seed` keys the cache on. The regress key
  hashes the binary, `data/`, bakes and env. Master 3109a9cbc's archive (rf-bisect) gives the same keys in
  rf-gen2fsm and in main, and none of them is in ab-cache.
- Once archiving works, a ratchet commit (data/regress only, outside replay-at's BIN_PATHS) resolves to the
  wave's archive under its merge-commit parent. A sides then hit unless the branch changed `data/` (5 of 59
  merges, research/speed/agent-time.md).

Expected: −3.3 h gate hold and −2 h build hold per 12 h. Gate use falls from about 92% to about 65%.

## Box capacity (16 cores, scope 50 GB)

| replays running | rsf_server rustcs | CPU busy p50 / p90 | box MemAvailable p10 |
|---|---:|---:|---:|
| 0 | 0 | 22 / 26% | 52 GB |
| 5–7 (one gate) | 1 | 72 / 85% | 41 GB |
| 5–7 (one gate) | 2 | 87 / 97% | 29 GB |

A replay child's RSS is p50 1.29 GB, p90 1.46 GB, and it is single-threaded.

## Proposals (not implemented: lock and A/B policy belong to main)

1. **Land fix-steamlib.** Above; no semantic change.
2. **A small lane (done, fix-gatequeue, tools/locked.sh header):** a second gate slot only for small
   ab-bytes/det-twice holds (≤12 entries), capped at `-j 3`. It costs at most +4.4 GB and 3 cores and
   targets the 5.7 h/12 h small waits. Bytes can't move: each entry replays in its own child.
3. **No second full slot, no lower -j:** with one gate and two heavy rustcs the CPU is already 87–97% busy. A
   second full A/B would only slow both, and it adds about 9 GB beside 2 × 12 GB of rustc.
4. **Filtered A/B by default: no.** ab-needed returns ALL for 49 of 59 merges (agent-time.md). Its narrowing
   was rejected as unsound.
5. **Repeated full A/Bs per branch:** clocks ran 4 in 12 h, gen2fsm 4, subs 3, queue 4. The brief says one per
   push; enforcing that is a coordination call.
