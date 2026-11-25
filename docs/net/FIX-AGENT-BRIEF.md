# Agent brief

Every agent reads this first; the task names the area and causes.

## Setup

- `git -C /srv/agents/work/rustframework worktree add /srv/agents/work/rf-<area> -b fix-<area> origin/master`,
  then `ln -s /srv/agents/work/rustframework/out /srv/agents/work/rf-<area>/out`. Build there.
- Never write into the main checkout, logs included (untracked files there make merge waves skip branches): use `out/<area>/`.
- Push `fix-<area>`; never merge into master; stage only your files. Long-lived worktree: `git merge origin/master` early.
- Read docs/net/REPLAY.md (the core; reference under docs/net/replay/ on demand) and your area doc (docs/server/SERVER.md § Subsystem index).
  Everything else on demand.

## Loop

1. Read the cause's rows in `out/botfarm/<run>/triage.md` (PROBES.md § Triage); run its offline repro (~10 s, no vanilla); read the first differing values.
2. Read vanilla (`out/decomp/26139947/src/Assembly-CSharp/`; `task rsre -- xref …`). Unclear values: probe them (PROBES.md).
   Don't guess between full runs.
3. Fix ours (`/// port: Type.Method`, `#[port]` where cheap; SERVER.md § Port ledger convention). Repro until the cause is
   gone; check its other windows.
4. Fast loop: `regress checkpoint <entry> --at-firstdiv` → `tools/retry.sh <entry>@k`, checkpoint-pinned windows only
   (REPLAY.md § Checkpoints).
5. Ports: `task port:queue -- <system|Type.Method>`, callees first (`--ready`). Never approximate an unported callee:
   port it, or tag equivalent code `/// port:`.
6. Prefer the engine-free vector-checked crates (rsf-io/deploy/farm/vehicle/npc); replay for wiring.
7. Large unported system: port the observable part if bounded, else write it up (what vanilla does, size).

Tools before any temporary trace or print rebuild: REPLAY.md § Which tool. Never write a scratch decoder.
Your run of an entry: `replay regress mine <entry>`; out/regress is shared, never pick a run dir by `ls -t`/mtime.
Prunes (`--keep 3`, merge waves too) delete in-flight run dirs: copy yours out first (fix-benchinfra: a lease).
regress serves cached outcomes: an on/off or A/B check needs `--fresh` (ab-bytes, det-twice pass it).
Replay binary at a sha: `tools/replay-at.sh` (builds on buildbox, `RBUILD_PREFER=remote-only`); entry broke on
master: `tools/regress-bisect.sh <entry> <good> <bad>`.

## Vanilla access

- Own clone only, never the main install or farm0/farm1:
  `cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<area>`.
- Port 29100 + 20·k, k unique per area; check `ss -ltnu`, `free -g`. One RustDedicated per clone.
- Recaptures run on this box: `tools/botfarm repro up --server-dir <clone> --port <p>`, `run`, `down` (REPRO.md).
- Truth: pass the world (truth-run.sh defaults SEED=1); stage under out/truth-stage/<you>/.
- Never write shared out/truth, out/physics, out/building, out/tap-bin, out/plugins. Plugin host: a branch-local dir.
- Stop everything you start (`repro down`; confirm the pid is gone). Remove your clones.

## Locks and waiting

- `tools/locked.sh build|gate|vanilla <cmd>`, never a raw `flock` (mechanics: its header). Every cargo build/test/clippy
  compiling rsf-server or replay: `tools/locked.sh build nice -n 10 cargo … -j 4`; one acquisition per job.
  `BUILD_SLOTS` local slots (default 2); overflow to buildbox is automatic (`REMOTE_SLOTS=0` opts out).
  A bare cargo's rsf_server rustc queues for a slot by itself (tools/rustc-wrap.sh), and every local rsf_server rustc
  then waits for the one `heavy` lock (12–14 GB each); a long wait there = another tree's rsf_server compile.
- `gate` = full regress runs, pins, replay batches, sweeps; never a filtered regress. `vanilla` = servers, truth, repro (~6 GB each).
- One heavy job at a time: a build, ≤2 replays, one world check, or one vanilla. Output to a log; background past 60 s.
- Wait: run the job with run_in_background and end the turn. A condition (a ready line): background
  `timeout N bash -c 'until <cond>; do sleep 30; done'`, capped, on a file your job writes. The bash-guard hook blocks
  Monitor; never `tail --pid` (it waits on its own shell), `pgrep` conditions or `echo waiting`.
- Scratchpad = shared tmpfs: scripts only, in `<scratchpad>/<area>/`; dumps and replay output in `out/`. Delete only yours.
- Logs: read tail/score lines only; grep/tail ≤20 lines, ranged reads ≤60 lines; never Read JSON/jsonl/captures whole.

## Gate before pushing

- Iterating: `cargo check -p <touched>` or the one binary, plus single named tests. Never clippy, `task test`, `task lint`
  or a workspace-wide test build. rsf-server: `cargo test --profile sim --no-default-features -p rsf-server --test server <name>`
  (SERVER.md § Tests).
- Filtered regress: `nice -n 10 <bin> regress run -j 2 <entries>` (or `--quick <area>`), ≤10 entries, never a full run.
- Before pushing, once, after the last `git merge origin/master`: `tools/prepush.sh` from the worktree root, backgrounded
  (what it checks: its header), plus your named tests (confirm ≥1 ran). Push only on `prepush PASS`; re-run after a
  later commit of yours.
- prepush runs clippy + the test build (`--quick` = `cargo check`, iterating only). A wave failure drops your branch
  (the rest retry) and comes back as `NOT LANDED <branch>: <check>: <files>`. Before pushing, also run the touched crates' own tests, filtered to the changed
  modules: `RBUILD_PREFER=remote tools/locked.sh build nice -n 10 cargo test --profile sim --no-default-features -p <crate> -j 4 -- <module>::`
  (backgrounded; confirm ≥1 ran). The merge wave runs the full test suite as the gate.
- After prepush PASS, push as-is when `git merge-tree` vs origin/master is clean and no file changed on both sides;
  re-run prepush only on overlap (the gate tests the merged tree).
- A new port fn vanilla calls without `data/vectors/server` vectors: capture, or trailer `Vector-Skip: <Type.Method>: <why>`.
- Never `regress run --update`. Accept only with measured vanilla evidence: `--accept "<reason>" <names>`, never blanket,
  plus trailer `Regress-Accept: <entry>: <reason>` (a toml-only accept fails merge-wave).
- Each pin section the code reads needs a `data/pins.toml` entry (method, or `[none]` + reason); an added method needs trailer
  `Pin-Add: <Type.Method>: <why it can't be seeded>`. Pin only unseedable vanilla state; unpinning is progress.
- First `tools/ab-needed.sh $(git merge-base origin/master HEAD) HEAD`: on `skip: …` don't A/B; add trailer
  `AB-Skip: <reason>` (tools/README.md; the wave's byte ratchet checks it). Else A/B the entries it prints.
- A/B against your parent commit's binary (`git merge-base`), never a stale base or the newest out/bin. Bench and
  A/B binaries: `tools/replay-at.sh <sha>` (out/bin archive, else one shared buildbox build), never a dirty tree or
  a private -base worktree. Repeat A/Bs are cheap: ab-bytes reuses a side it already ran (REGRESS.md § Perf-only). Never edit a script a running job executes.
- Pin 1–3 windows your fix cleared (`task regress:pin`, name `<area>-<cause>`). Run `tools/fixgate.sh` only if the task says so.

## Breadth pass

Port first, exact later: a breadth task names a system or vanilla types, and its goal is emptying their queue, not replay parity.
- Callees first (`--ready`). The census leaves much system code unowned, so also seed by type: `task port:queue -- <T.M>`
  on each type's entry points. Port faithfully from the decompile: same branches, order, constants and float widths.
  Anything unclear gets `// TODO(exact): <what>` at the line, never a guess.
- System code lands in its engine-free crate (rsf-ai, -vehicle, -io, -deploy, -farm, -npc), with unit tests from decompile
  cases. A callee owned by no system (queue owner `-`: BaseEntity, triggers, inventory) becomes an `Env` trait method there.
- Core types (BasePlayer, BaseEntity, BaseNetworkable, BaseCombatEntity, Item, ItemContainer, …) land in rsf-server, in new
  files: `pub fn` + `#[port]`, nothing calling them, trailer `Vector-Skip: <T.M>: breadth pass, unwired; capture in exact pass`.
- Unity built-ins (Mathf, Vector3, Quaternion, Transform) come from `rsf-unity`. One it lacks: `TODO(exact)`, never from memory.
- Don't wire into rsf-server: wiring, vectors and replay are the exact pass.
- No fixgate, regress or vanilla server: `cargo check`/`cargo test -p <crate>`, then prepush. Push every 20–50 methods;
  the merge wave runs full regress.
- Handover: queue position, `TODO(exact)` count, `Env` methods added.

## Rules

- Never pgrep -f / pgrep -x / pkill -f / killall, even read-only; use printed pids or `ps -o pid,args --ppid <pid>`.
- Never rm lock/marker files under out/; rm with variables: `"${x:?}"`.
- Never rebase, amend or force-push a pushed branch; merge. Never `git stash -u` in an rf-* worktree (eats the out symlink).
- Side state goes in an existing index or component, never a new ECS component or Resource: a first insert reorders
  same-frame sends (an NPCNetworking component moved 28 entries). Byte A/B wide (replay/REGRESS.md, "Perf-only changes").
- Keep `rsf_server::validate` wording stable (it is the cause key). `RSF_WORLD_TRUTH` must be absolute (cargo test's cwd is the crate dir).

## Handover and report

- Update the handover at every push (results, run dirs, staged truth, in-progress edits, a "files read" map path:range + fact),
  so a compaction or restart loses nothing.
- Report ≤20 lines to "main" via SendMessage: per cause fixed / partly / not with before→after counts; shas; regress scores;
  clones left; deferred work + size; which tool answered what, what was missing.
