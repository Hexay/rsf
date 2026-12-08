# monooracle handover

The spike is done; the write-up is research/mono-oracle.md.

- Harness: tools/mono-oracle (bin `mono-oracle`). It is its own cargo workspace, which keeps a root
  manifest/lock change from selecting ALL regress entries.
  Results come from `check`, `fuzz 1000000`, `floatcheck` and `bench`, run in `out/mono-oracle/`
  (the latest fuzz output is `out/mono-oracle/fuzz.log`).
- Status: 9 ports exact on 22,341 vanilla rows, and 10 cases × 1M fuzz inputs found no value
  mismatch. One NaN-bits difference: `rsf_unity::mathf::smooth_step` returns the other operand's
  NaN when two inputs are NaN. It is not fixed.
- Gotcha: Mono needs `-O=-float32` (UnityPlayer.so passes it). Without it Mono rounds every op,
  matching CoreCLR and not vanilla (`RSF_MONO_FLOAT32=1` reproduces this).
- The CoreCLR comparison was a throwaway C# reflection runner in the scratchpad; it is not tracked.
  The numbers are in the doc.
- Clones and servers: none. Mono reads the shared install read-only.
- Next: a vector-replay mode (`pre` → managed object graph → compare `post`), piloted on rsf-io
  (doc § Covering rsf-server systems).
