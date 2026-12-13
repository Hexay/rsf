# Client agent brief

Rules for an agent on the graphical client (rsf-game, rsf-assets, UI crates, client tools). Design and reasons:
research/client/fleet-plan.md. Server agents: docs/net/FIX-AGENT-BRIEF.md. This fleet runs on the Windows machine.

## Setup
- Windows, Git Bash: `py -3`, absolute paths or `git -C`, no `cd X && …`. Background anything past 60 s and wait
  for its notification.
- Own target dir, seeded, never cold: `sh tools/seed-target.sh iter <repo>/target-<lane>`, then
  `CARGO_TARGET_DIR=<that> CARGO_BUILD_RUSTC_WRAPPER=sccache cargo fid`. rsf-game only through `cargo fid`,
  `fid-clippy`, `fid-test` (any other package set or linker rebuilds Bevy). Delete the dir when the lane ends.
- Check C: free space before a seed or a cold build (a target dir grows to 4-7 GB); under 10 GB free, stop and
  tell main. Never render or build at `-j8` while RustClient runs; under 4 GB free commit, wait.
- Never `cargo fmt`. Never `git worktree remove` a tree holding an `out` junction; a client worktree has a real `out/`.
- Stage only your lane's paths (`git add <paths>`); no `-A`, no `commit -a`, no push to master.

## Lanes
One agent per lane; a lane edits only its paths. Lane letters: fleet-plan § 3.2.

| Lane | Owns | Oracle | Shader UUID `…7aNN` |
|---|---|---|---|
| A materials | rsf-game `material/`, `rust_surface*.wesl` | shader-oracle sweep / `run` | 1x, 7x |
| B world draws | `prefab/`, `spawn.rs`, `lod/`, `world/` | drawmatch (needs G1); census | - |
| C sky, clouds, fog | `sky/`, `lighting/` (not post) | statediff | 4x, 5x, cx |
| D terrain, grass | `terrain/`, `grass/` | statediff, `fidelity passes` | 2x, 6x |
| E water | `water/` | statediff | 3x |
| F post stack | `post/`, post shaders | tier-2 pass targets (G1), shader-oracle | 8x |
| G renderer | `rrp/`, `probe/` | `fidelity passes` | 9x, bx |
| H animation | rsf-assets `anim/`, rsf-game `anim/` | interpreter tests; posediff (G3) | ax |
| I characters, J effects, K audio | new `character/`, `fx/`, `audio/` | G3, G4 | dx |
| L UI | `crates/rsf-flexbox`, `crates/rsf-ugui*`, `tools/uioracle`, `data/vectors/ui/` | uioracle vectors (install's DLLs) | ex |
| M gameplay | `play/`, `player/`, `autopilot/` | rsf-server: autopilot, `task replay` | - |
| N tooling | `tools/fidelity`, `tools/shader-oracle`, `tools/il2cpp`, `tools/client-*`, rsf-game `load/` | selftests | fx |

- Shader handles are `6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7aNN`: take the next free NN in your range and Grep the
  UUID across `crates/rsf-game` before adding it. A duplicate silently replaces the other module and shows up as
  "no entry point was found".
- Shared files (`app.rs`, `main.rs`, `cli.rs`, `spawn.rs`, `Cargo.toml` features, shared `.wesl`): the owner lane
  edits them; anyone else asks main. New subsystem: default-off cargo feature and compiling stubs first, shared
  wiring last. A runtime WESL edit must pass naga before commit. One agent at a time on renderer-wide work (G).
- No render lock: check free commit, render one scene set at a time.

## Queue
`task client:queue` writes `out/client/queue.tsv`: lane, item, evidence, `next`. It reads the last gate run's
reports, so run the gate first. Generators: `tools/client-queue/<source>.py`, one per source.
1. Take the top row of your lane that nobody holds. An item is a group (a shader family, a UI type, a global
   prefix), not one value.
2. Run its `next` command. The oracle's report names the first wrong value.
3. Vanilla unclear: `task rsre -- show <build> <Type> --client` (managed UI DLLs), `task il2cpp -- decomp
   "<T>::<M>"` (client native), research/il2cpp/. Never guess a formula, never from memory.
4. A `TODO:` row names the tool or capture it waits for. Tooling: lane N. Capture: § Needs the human.
5. UI ports carry `/// port: Type.Method` per method; the queue subtracts those tags. A UI vector test prints
   `<suite> vectors: N scenarios, … D differ` (crates/rsf-flexbox/tests/vectors.rs) so the gate ratchets it.

## Gate
`task client:gate` (background it; `tools/client-gate.sh`), honouring `CARGO_TARGET_DIR`. It runs:

| Check | What | Ratchet `data/client-gate/` |
|---|---|---|
| clippy | `cargo fid-clippy` | errors, warnings may not rise |
| test | `cargo fid-test` | passed may not drop; failed 0 |
| assets | rsf-assets tests (anim, layout, typed; install-backed) | same |
| ui | rsf-flexbox + rsf-ugui* tests and vector suites | scenarios may not drop; differ 0 |
| msg | rsf-client message layer: captures through the decoders, client-sent builders, rsf-server round trip (docs/client/MESSAGES.md) | typed fraction, typed names may not drop; errors, unknown 0 |
| sweep | shader-oracle sweep, 10 materials per family of `sweep-families.txt` | matching materials and terms within one 8-bit step may not drop |
| statediff | ours rendered at each `out/state/26140533/run*` pose, diffed per layer and scene | matched may not drop; open value, keywords, only_a may not rise |

- A check whose data is absent prints `SKIP … !!!` and is not judged. `--only a,b` runs a subset; `--no-render`
  skips statediff. Logs and reports: `out/client/gate/`.
- Before every commit: the checks your diff reaches (`--only`), and the full gate before handing a branch over.
  A red gate is not committed.
- Agents never ratchet. `--update` (main only, on the integration branch) rewrites the tomls, tightening only:
  a worse value stays a failure. Never hand-edit a ratchet to loosen it; a deliberate trade is main's decision,
  with a `Fidelity-Accept: <check>.<key>: <reason>` trailer.
- A new check or metric: add it to the gate with its ratchet in the same commit.

## Facepunch's code and assets
- Never copy Facepunch code, shaders, decompile or IL into a tracked file: names, counts, offsets and numbers
  only. `out/` is untracked; `out/decomp/` and `out/il2cpp/` stay there.
- Assets, shader bytecode and DLLs are read from the player's install at run time, never shipped or committed.
- Derived shader translations (DXBC → WGSL/SPIR-V) are cached only in the user's cache dir
  (`%LOCALAPPDATA%`, never the repo, never `out/` of a shared tree).
- Vectors hold numbers and names only (research/client/exp-ui-transpile.md § Vectors).
- No EAC bypass; RenderDoc and Frida only on the user's own client, launched by the user.

## Needs the human
- Any new vanilla value from a running client: the capture pack G1-G6 (fleet-plan § 3.1). The user launches
  RustClient, connects and pastes the printed lines; ask main, never drive the client yourself.
- Deleting target dirs or `out/` data you did not create; choosing a disk; a client build update.
- Not needed: anything read from the install (bundles, managed DLLs, shader blobs), the surviving
  `out/state/26140533/run1..4` dumps, `out/tap/*`, `out/il2cpp/26140533`, tests, sweeps, vectors.

## Report
≤20 lines to main: item taken, oracle before → after, gate summary lines, shas, queue rows cleared or added,
what waits on a capture or tool.
