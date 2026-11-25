# tools/

Subdirectories with their own README (rsre, il2cpp, protoschema, shader-oracle) document themselves.
Each script's header holds its usage; this lists the push → wave path.

## Before a push

| Script | Use |
|---|---|
| `prepush.sh` | once before pushing, backgrounded (its header) |
| `ab-needed.sh <base> <head>` | whether the change needs a byte A/B, before any `ab-bytes.sh` |
| `ab-bytes.sh <A> <B> <entry>…` | byte A/B of two replay binaries (docs/net/replay/REGRESS.md § Perf-only changes) |
| `replay-at.sh <sha>` | a replay binary for a commit: `out/bin/<sha>`, else a buildbox build |

### `ab-needed.sh`

```
tools/ab-needed.sh $(git merge-base origin/master HEAD) HEAD
```
Runs `porttags select -v` over the diff. A/B needed: the entry names on stdout (exit 0), so
`e=$(tools/ab-needed.sh B H) && tools/ab-bytes.sh <A> <B> $e`; `ALL` (a linked crate, `data/`, a
changed fn reaching no port fn) lists every entry. Not needed: `skip: <reason>` (exit 3) when no
changed tag is in any entry's coverage (a canary counts only if its coverage holds one) and no entry
toml changed: tests, tooling, unwired breadth ports, and comment/doc-only edits outside rsf-server
(same tokens, `porttags/src/comments.rs`; rsf-server's `#[hit]` reads its doc tags). A tag in no coverage that already existed at
`<base>` (newly instrumented, 800088ffc) forces ALL. Put the line in the commit as `AB-Skip: <reason>`;
the wave's byte ratchet (docs/net/replay/MERGING.md § Byte ratchet) shows any entry it moved after all.

## The wave (coordinator)

| Script | Use |
|---|---|
| `merge-batch.sh` | tracked source of the installed `out/coord/merge-batch.sh` |
| `merge-wave.sh` | merge, gate, regress ratchet, byte ratchet, push (MERGING.md) |
| `docs-only.sh <base>` | the docs-only fast path's allowlist |
| `wave-hashes.sh` | per-entry output digests, `out/wave-hashes/<master>/` |
| `mq-scratch.sh <dir>` | scratch clone + local origin for merge-batch dry runs (`MB_ROOT=`) |
| `wave-tools-test.sh <dir>` | script tests of the above |
