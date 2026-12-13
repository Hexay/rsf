# C: disk survey (2026-12-12, read-only — nothing deleted)

Sizes in GB, measured with reparse points skipped. "Unique" = bytes not hard-linked elsewhere
(`tools/seed-target.sh` hard-links, so a seeded target dir frees less than its apparent size).

## Headline

- **C: is the only volume** (930.5 GB NTFS). No second drive, no removable disk: everything must come from C:.
- **Free space is 2.7–10.5 GB, not 22**, and moved during the survey (10.5 → 2.7 → 4.2) because other
  sessions are building right now: `cargo fid-clippy` / `cargo check --profile iter` into `target/`,
  plus `target-fleet` (5.0) and `target-post` (2.8), both written 18:13. Builds can hit os error 112 at any moment.
- Goal ≥80 GB free needs ~75 GB reclaimed. The recommended set below gives ~79 GB with only cheap regeneration;
  one user-decision item (Docker or `mapx-trace`) is needed for real margin.

## Repo: target dirs

| Path | Size | Unique | Last write | Category | Command (NOT run) |
|---|---|---|---|---|---|
| `target/debug/incremental` | 17.5 | ~17.5 | 12-12 | regenerable: next dev build non-incremental once (minutes) | `Remove-Item -Recurse -Force C:\Users\Hexay\rust_server_framework\target\debug\incremental` |
| `target/sim/incremental` | 13.9 | ~13.9 | 12-12 | regenerable: next `--profile sim` build non-incremental once | same, `...\target\sim\incremental` |
| `target/iter/incremental` | 1.9 | | 12-12 | **live now** (fid-clippy) — leave | |
| `target/debug` rest (deps etc.) | 13.9 | | 12-12 | regenerable, cold dev build; seed source — keep | |
| `target/sim` rest, `target/iter` rest | 3.6 + 2.7 | | 12-12 | keep: seed source for every agent target (cold sim ~15 min, iter ~9 min) | |
| `target-skin` | 11.4 | 10.1 | 11-21 | safe: stale session | `Remove-Item -Recurse -Force ...\target-skin` |
| `target-state` | 5.8 | 4.5 | 10-28 | safe: stale session | `Remove-Item -Recurse -Force ...\target-state` |
| `target-capture` | 4.5 | 3.2 | 11-21 | safe: stale session | `Remove-Item -Recurse -Force ...\target-capture` |
| `target-fleet`, `target-post` | 5.0, 2.8 | | 12-12 18:13 | **never (live, other sessions)** | |

`target/` total 53.5 (debug 31.3, sim 17.5, iter 4.6). Deleting `incremental/` requires no cargo running against that profile.

## Repo: out/ (total ~20 GB)

| Path | Size | Last write | Category | Command (NOT run) |
|---|---|---|---|---|
| `out/physics/cache` | 4.9 | 10-28 | regenerable (memory note lists it safe); rebuilt by next `task physics:bake`, cost not measured | `Remove-Item -Recurse -Force ...\out\physics\cache` |
| `out/physics/<build>*` | 0.65 | 10-30 | keep: replay baselines move on rebake | |
| `out/il2cpp/26140533/ghidra` (project) | 2.9 | 11-21 | regenerable at high cost (Ghidra import + on-demand analysis); keep | |
| `out/il2cpp` rest (`inspector`, `ghidra-in`, dll, metadata) | 2.3 | 11-21 | regenerable from the client install of **26140533** only — Steam now has 26729616, so effectively irreplaceable | |
| `out/state/26140533` (run1–4, clockcheck, perf) | 2.8 | 10-29 | **never: human-driven vanilla client sessions** | |
| `out/replay` | 2.5 | 10-30 | regenerable: `task replay` / `task gate` outputs | `Remove-Item -Recurse -Force ...\out\replay` |
| `out/tools` (ghidra 1.4, jdk25, frida, dotnet10) | 2.1 | 11-21 | regenerable by download + venv setup; Taskfile il2cpp tasks run from it — keep | |
| `out/exp` (dxbc-translate) | 0.9 | 12-12 | live experiment — keep | |
| `out/oracle` | 0.8 | 10-29 | mixed incl. `rdc`/captures — needs user decision, small | |
| `out/tap` (incl. `25675327-realclient`) | 0.08 | 10-28 | **never: real-client sessions** | |
| `out/truth` 0.13, `out/decomp` 0.10, `out/physx` 0.02, rest | <0.4 | | regenerable (`task truth`, `rsre snapshot`); not worth touching | |

`out/corpus`, `out/botfarm`, `out/fidelity` do not exist in this checkout (the 41 GB `out/fidelity` in the memory note is gone).

## Sibling dirs and worktrees

| Path | Size | Unique | Last write | Category | Command (NOT run) |
|---|---|---|---|---|---|
| `C:/Users/Hexay/rsf-target-{bake,bm2,power,rpcs2,teams,tp}` | 23.4 | 14.9 (4.4/1.4/1.5/2.6/2.2/2.8) | 11-21 | safe: finished agents' targets, no process uses them | `Remove-Item -Recurse -Force C:\Users\Hexay\rsf-target-bake` (×6) |
| `C:/Users/Hexay/rsf-wt-bench` | 0.01 | | 10-25 | detached worktree, 18 dirty files, no junction — user decision, no space | |
| `.claude/worktrees/agent-*` (7 registered) | 0.01 each | | 10-30 | no space to gain | |

Worktree state (all last commit 10-30): a29f ahead 2; a315 ahead 1, **14 dirty**; a6f8 ahead 5, **2 dirty**;
a7f3 merged (0 ahead); a9dc ahead 4; aaf8 ahead 4; aef5 ahead 5. **Six hold a live `out` junction → main `out/`**
(a29f, a315, a6f8, a9dc, aaf8, aef5). Five more unregistered leftover dirs (a01c, a5bb, a6fb, aeff, af5e) are empty/tiny.
`.claude/worktrees/rust-map-explorer` is itself a **junction to the whole `C:/Users/Hexay/rust-map-explorer` repo** (43 GB).
Never `rm -rf` / `git worktree remove` anything under `.claude/worktrees` before `cmd /c rmdir <wt>\out`
(and `cmd /c rmdir ...\worktrees\rust-map-explorer`). Recommendation: leave worktrees alone — nothing to reclaim.

## Game builds

| Path | Size | What | Category |
|---|---|---|---|
| `C:/Program Files (x86)/Steam/steamapps/common/Rust` | 52.3 | Rust client 26729616 (only Steam library) | **never: capture target** |
| `.../Steam/steamapps/workshop` (252490 = Rust, 241100) | 12.0 | Workshop skins | needs user decision; Steam re-downloads |
| `.../common/Marvel Contest of Champions` | 7.2 | game | needs user decision |
| `C:/steamcmd/.../rust_dedicated/HarmonyMods/mapx-trace` | **25.9** | rust-map-explorer worldgen traces, 10-17 | needs user decision (other project; memory: not cheaply regenerable) |
| `C:/steamcmd` rest | 7.1 | dedicated server 25902425 (Bundles 4.9) | keep: only bootable 2634 install here |
| `C:/rust-builds/public-27148878` | 5.2 | full install, 12-08 | needs user decision: same exe + Assembly-CSharp hash as rustmapgen copy |
| `C:/rust-builds/rustmapgen-27148878` | 5.2 | same build + rustmapgen mods | keep (other project) |
| `C:/rust-builds/289-26139947`, `288-25129933`, `287-24253458`, `24983602` | 0.5 total | Managed-only archives, referenced by `research/client/build-move.md`, exp-*.md | **never** (tiny, source of decomp) |

`C:\rust-builds\staging-26139947` (referenced by BOTFARM-RUN.md, ANTIHACK.md) is absent.

## Cargo / caches / temp

| Path | Size | Category | Command (NOT run) |
|---|---|---|---|
| `~/AppData/Local/Mozilla/sccache` | 2.8 | safe but in use now; low value (0 cross-target-dir hits) | `sccache --stop-server; Remove-Item -Recurse -Force $env:LOCALAPPDATA\Mozilla\sccache` |
| `~/.cargo/registry` 1.6, `~/.cargo/git` 0.04, `~/.rustup` 4.3 | | keep (re-download otherwise) | |
| `%TEMP%\claude\C--Users-Hexay-rust-map-explorer` | 2.2 | safe if no rust-map-explorer session is open (12-08) | `Remove-Item -Recurse -Force` that dir |
| `%TEMP%\5jxrkezd` 1.9, `%TEMP%\mapx-deflate` 0.5 | 2.4 | safe (12-08/09 leftovers) | `Remove-Item -Recurse -Force` each |
| `%TEMP%\sccache-build` | absent | | |
| `~/AppData/Local/pip` | 3.0 | safe | `py -3 -m pip cache purge` |
| `~/AppData/Local/uv` | 4.7 | regenerable; may be hard-linked into venvs | `uv cache prune` |
| NVIDIA `DXCache` 1.3 + `GLCache` 0.15, `ms-playwright` 2.1 | | regenerable, small; DXCache rebuilds on next game start | |

## System

| Item | Size | Note |
|---|---|---|
| WSL `AppData\Local\wsl\{55cfa206-…}\ext4.vhdx` | 49.5 | last write 11-21; shrinks only via delete-inside + `wsl --shutdown` + elevated `diskpart compact vdisk`. Inner free space not measured (any `wsl` call boots it and inflates the pagefile). Needs user decision |
| Docker `AppData\Local\Docker\wsl\disk\docker_data.vhdx` | 14.5 | untouched since 10-30, Docker not running. Needs user decision: `docker system prune -a --volumes` + compact, or uninstall |
| `pagefile.sys` | 16.0 | system-managed, 0.5 in use; do not shrink (rustc commit-limit OOMs) |
| `hiberfil.sys` | absent | |
| Recycle bin | 0 | |
| `C:\Windows\SoftwareDistribution\Download` 0.7, `C:\Windows\Installer` 6.4, `C:\$WinREAgent` 1.6 | | only via `cleanmgr` / `Dism /Online /Cleanup-Image /StartComponentCleanup` (elevated); gain unknown, likely 2–6 GB |

Other large non-project data in the profile (user decision, listed for scale): `Videos` 54.3 (`Videos\RUST` 26.0, last
2025-10), `clash` 43.9, `rust-map-explorer/rust-seed-reversal/traces` 31.7, `Downloads` 26.8, `Documents` 25.5,
`.minecraft` 14.5, `usage-mirrors` 13.5, `.agentsview` 12.6, `Desktop` 12.3, `PrismLauncher` 10.5, `gloobol` 10.2.

## Recommended set (least regeneration cost)

| # | Item | Reclaim | Cost |
|---|---|---|---|
| 1 | `target-skin`, `target-state`, `target-capture` | 17.8 | none (stale) |
| 2 | six `rsf-target-*` | 14.9 | none (stale) |
| 3 | `target/debug/incremental` + `target/sim/incremental` | 31.3 | one non-incremental rebuild per profile; needs cargo idle |
| 4 | `out/physics/cache` + `out/replay` | 7.4 | rebake cache on next bake; re-run replays on demand |
| 5 | stale `%TEMP%` dirs + pip cache | 7.6 | none |
| | **Total** | **~79** | → ~83–89 GB free from today's 4–10 |

Margin (pick one, user decision): Docker vhdx 14.5, `C:/steamcmd/.../mapx-trace` 25.9, `Videos\RUST` 26.0 (move off-machine),
`C:/rust-builds/public-27148878` 5.2.

Risks: (a) items 1–2 share hard links with `target/`; figures are the unique bytes, apparent sizes are larger.
(b) item 3 must not run while `fid-clippy`/sim builds are live — they are right now.
(c) the capture pack is 60–80 GB and build folders add more, so 80 GB free leaves no headroom with 4+ concurrent
target dirs at ~5 GB each; take a margin item. (d) no path in the set contains a junction; worktrees are excluded on purpose.
