# emit handover (fix-emit2)

Design: research/emit/DESIGN.md; rsf-io pilot: PILOT.md; ECS binding: CORE.md (goal 3).
Generated Rust stays in out/emit/ (untracked) until the user approves committing it.

## State
- rsf-server tags: `tools/emit-server.sh` (emit, then type-check through tools/emit-check, built in out/emit/check).
  Was 76.9% todo!-free after merging master; push 1 adds Nullable/`?.`/`??`, lifted ops, box/unbox,
  newarr, lambdas (Rc<Cell> captures), struct functional update, constrained calls, by-ref copy-in/out,
  inline field stores, Unity Vec2/Ray/Bounds/Matrix4x4 values; async/iterator methods refuse whole.
- Emitter tests: `dotnet test tools/rsre.Tests --filter EmitTests`.
- rsf-io pilot regression: `tools/emit-io.sh && tools/emit-check.sh && tools/emit-ab.sh`: unchanged
  (1952 both, 0 emitted fails).

- Core ECS binding (CORE.md): `tools/emit-core.sh`, then the rsf-server `emit_vectors` test (local).
  Of 193 vectors: 76 pass emitted, 2 fail, 115 skip. The 2 fails come from a hand-port gap
  (`health_port::set_health` skips the base OnHealthChanged).

## Gotchas
- A binding member must call the tagged probed port. Vanilla-inlined callees (`[AggressiveInlining]`)
  must not go through one.
- prepush runs in a temp clean worktree when the tree holds uncommitted work (coordinator rule).
- Run rsre.dll with DOTNET_ROLL_FORWARD=Major on this box (no .NET 9 runtime).
- `tools/locked.sh` may route a cargo job to buildbox, which lacks out/emit: emit compile checks run local.
- A property tag resolves to both accessors: UnityMap picks by the fn name (`set_…` = setter).
- `LdElema.Type` is `object` for `ldelem.ref`: take the array expression's type (Places.cs).
- `default(Quaternion)` is all zeros, not identity.
- rsf-unity has `[lib] test = false`: its tests live in crates/rsf-unity/tests/.

## Next
- Remaining blockers: TryCatch, Await/Yield (refused whole), by-ref LdFlda into Assembly-CSharp callees,
  Color/Vector4, Deconstruct, StringToInt (`report.json`, ranked by `PrintSummary`).
