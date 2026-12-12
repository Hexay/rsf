# Experiment: unattended C# → Rust port judged by the original DLL (Facepunch.Flexbox)

2026-12-12, branch wip/client-animation. Question: can a fleet port the managed UI stack (Flexbox,
Rust.UI, TextMeshPro, UnityEngine.UI layout) with no human capture, each port judged by the
install's own DLL? Follows exp-managed-ui.md (the DLLs ship real, unobfuscated bodies).

**Answer: yes for Flexbox, end to end, in one sitting.** `crates/rsf-flexbox` matches the install's
`Facepunch.Flexbox.dll` bit for bit on every scenario the oracle could finish:

| set | scenarios | node rects | differ | where |
|---|---|---|---|---|
| ratchet (tracked) | 600 | 11,415 | 0 | `data/vectors/ui/flexbox/FlexElementBase.PerformLayout.jsonl` (2.5 MB) |
| soak, seed 7 | 4,998 of 5,000 | 96,970 | 0 | regenerated on demand (`out/uioracle/`), 2 dropped: vanilla hangs |

A node rect = anchoredPosition, sizeDelta, preferred size (6 floats compared as bits) + dirty and
set-up flags, per node per layout pass. 164 of the soak's values are ±inf or NaN; they match without
canonicalising. An earlier 2,500 soak (generator one edit older, not kept): 2,499 ran, 0 differ.

## Oracle
`tools/uioracle` (C#, .NET 9 + Cecil; `sh tools/uioracle/run.sh <command>`; install found via
`--managed`, `RUST_SERVER_DIR`, or `--build` → `/srv/agents/work/rust-builds/<b>`, `C:/rust-builds/289-<b>`;
the DLL is loaded from there at run time, never copied):

- `refs [--dll X] [--surface T,…|*] [--methods]`: per method, the members it touches outside its
  assembly → the shim surface and the pure / transform / glue split (§ Fractions).
- `il <Type::Method>`: the IL. Needed: the decompile hides `neg` (§ Failure classes).
- `gen --seed --count`: seeded scenarios (own splitmix64, so the stream is runtime-independent).
- `run <scenarios> --out <vectors>`: builds each hierarchy on the shim, sets serialized fields by
  reflection from their C# names, fires OnEnable parents-first, calls the DLL's own
  `FlexElementBase.PerformLayout` on every layout root (absolute, or no flex parent) in hierarchy
  order, once per pass.
- `cover <vectors>`: Cecil lists every serialized leaf of every `IFlexNode` class in the DLL; fails
  when a leaf is never set, a bool lacks a value or an enum value is unused. Ratchet set: 110 / 110.
- `mathcheck`: the shim's Mathf vs the install's managed `UnityEngine.Mathf` (loaded in its own
  load context): 200,000 draws × 7 fns, 0 differ.
- `check.sh [vectors] [src]`: replays a vector file through the port. `transpile/`: § Transpile.

### Shim
Three stand-in assemblies under the real names (`UnityEngine.CoreModule`, `UnityEngine.UI`,
`Unity.TextMeshPro`; 316 lines). `refs --surface` on the 8 layout classes lists 53 members (41
CoreModule, 7 TMP, 4 UI); the shim implements those and nothing else. Type loading is lazy, so
attributes and unused classes (FlexTransition, FlexGraphicTransform) need no stand-in.
Not judged by anything (ours on both sides, the port mirrors the shim):

- `RectTransform.rect` / `SetSizeWithCurrentAnchors` (size = sizeDelta + parentSize × anchor span).
  Native in Unity. Exercised only by absolute roots and nested absolute elements; needs a handful of
  real-client readings (fidelity harness) before it is called parity.
- Activation order (OnEnable parents-first) and "one pass = every structural root once".
- `TMP_Text.GetPreferredValues`: a formula stand-in (one line, wraps into ceil(natural / width)
  lines). FlexText is checked around it; the port takes a `TextMeasure` trait.

### Vectors
One JSON object per line, in the server vectors' spirit (PROBES.md § Vectors): `fn`, `src`
(`gen:<seed>:<i>`), `pre.nodes` (pre-order; `p` parent index, `t` component class, `f` serialized
fields by C# name, omitted = the field initializer, `rt` RectTransform values, `text` the stand-in's
width / line height, `active`, `enabled`), `steps` (per extra pass: root `size`, `dirty` node list →
`IFlexNode.SetLayoutDirty(true)`), `post` (per pass, per node: 6 floats as 8 hex digits each + dirty
+ set-up flag). Floats in `pre`: an integral value as a number, else `"0x<bits>"`. Numbers only, no
Facepunch code. `crates/rsf-flexbox/tests/vectors.rs` replays the tracked file (`RSF_UI_VECTORS=<file>`
another, `RSF_VECTORS=<src>` one scenario; SKIPPED when the file is missing).

Scenario mix (ratchet): 4,506 FlexElement, 683 FlexColumnsElement, 910 FlexText, 492 FlexAspectRatio,
325 plain objects; every enum value, align-self, grow/shrink 0–3, px and % basis / min / max,
override sizes, padding, gap, scale (0–2), nested absolute elements with point and stretch anchors,
inactive and disabled nodes, auto-size roots; 48% have a second or third pass (resize and/or dirty
marks). Half the values sit on a 4 px grid, the rest are whole, half-pixel or arbitrary floats.
Real prefab trees: not done (rsf-assets is another agent's); the field-by-name loader would take them.

## Port
`crates/rsf-flexbox` (engine-free; depends on rsf-unity for Mathf and the int cast): 8 files,
1,330 lines, 50 `/// port:` tags: FlexElementBase, FlexElement, FlexColumnsElement, FlexAspectRatio,
FlexText's IFlexNode half, the child enumerator, FlexLayoutManager's queue. Hierarchy = an arena
(`Tree`, node ids); `IFlexNode` = a `Kind` enum; `ref` locals and captured locals of the three
local functions = `&mut` parameters; `static List SizingChildren` = a local.
Not ported: FlexTransition (29 methods, LeanTween), FlexGraphicTransform (17, mesh/Graphic),
FlexScopedUpdate (2). Ported but unjudged: `EnqueueLayout` / `FlushQueue` / `LayoutImmediate`: the
server DLL's `IsServerEnvironment()` returns true, so the queue never runs there.

## Measurement
Wall clock of this agent session (one model, no human input), from `date +%s`:

| step | minutes |
|---|---|
| read repo docs + the 2.8k-line decompile, write uioracle (shim, refs, gen, run), first oracle output | 8.9 |
| translate (6 source files + test harness) to first compile | 5.7 |
| first replay → bit-exact on 200 scenarios (2 replays) | 0.4 |
| soaks, vanilla hang diagnosed, watchdog + restart, ratchet set, cover, mutations, clippy, file split | ~12 |
| total to this report's numbers | ~27 |

Iterations to bit-exact: **2 replays**. One compile error (test harness borrow), zero in the
library. Replay 1: 163 of 200 scenarios differ, all one class. Replay 2: 0. Model tokens: not measured.
The timer covers one small, dictionary-free, text-free library: a floor, not a rate for TMP.

### Failure classes

| class | seen | detail |
|---|---|---|
| decompiler artefact: IL `neg` printed as `0f - x` | **yes, the only port bug** | 8 sites; `-x` and `0 - x` differ on a zero's sign (anchoredPosition.y = -0.0). Invisible in the C#; `uioracle il` shows it. Killed 163 / 200. |
| shim member shape | caught before the first run | `Rect.width` is a property, `SetLayoutDirty` is declared on `UI.Graphic`: `refs --surface` listed both. |
| vanilla non-termination | yes, 3 of 7,500 scenarios | FlexElement's grow/shrink loop never exits when a child with localScale > 1 sits within 1 ULP of its min: `value -= step / scale` and `allowance -= step` both round to no change. The port hangs identically (kept; a client-side guard is a product decision). |
| oracle state leak | yes | a hung worker keeps mutating the DLL's `static SizingChildren`; the next 3 scenarios hung too. `run` now restarts in a fresh process after a hang. Any static in a UI DLL needs the same care. |
| server build variant | yes | `IsServerEnvironment() => true`, `IsPrefabRoot => false`: the queue half is dead code in this DLL. |
| float→int on NaN / overflow | avoided | .NET 9 saturates, IL2CPP and Mono give INT_MIN (rsf-cast's rule). `FloorToInt(width / 0)` would give a column count of INT_MAX in the oracle only; the generator honours `[Min]`. A lint on `conv.i4` sites is needed before TMP. |
| float width | by design | the oracle is CoreCLR: strict f32, like IL2CPP. The mono-oracle would be wrong here (Mono widens to f64; rsf-unity's `wide`). The port uses plain f32 expressions. |
| float op order, struct copies, dictionary order, NaN payloads | no | Statement-for-statement translation kept order; Flexbox has no dictionary; `ref` struct locals mapped to `&mut`. |

Gate strength, 8 hand mutations of the port (reassociation, mul-before-div ×2, distribution,
Clamp → max/min, `neg` → `0 - x`, epsilon → 0, `a/2 - b/2` → `(a-b)/2`): ratchet kills 5, soak 6
(the distribution mutant differs in 3 of 4,998 scenarios: columns need more generator weight). The
other 2 are equivalent mutants (÷2 is exact; epsilon is one denormal).

### Fractions (`uioracle refs`, methods with a body, direct references)

pure = BCL + value math only; transform = hierarchy / RectTransform / component lookup (the
53-member kind of shim); glue = any other engine type. "reach" = glue through same-assembly callees.

| DLL | methods | pure | transform | glue | glue (reach) | top glue types |
|---|---|---|---|---|---|---|
| Facepunch.Flexbox | 181 | 63.0% | 22.7% | 14.4% | 28.2% | TMP_Text, Graphic, VertexHelper, LeanTween |
| Rust.UI | 611 | 47.5% | 13.6% | 39.0% | 61.2% | Graphic, UnityEvent, TMP_Text, CanvasGroup, VideoPlayer |
| Unity.TextMeshPro | 1,693 | 67.3% | 8.4% | 24.3% | 41.3% | Graphic, Material, FontEngine, Mesh, CanvasRenderer |
| UnityEngine.UI | 1,906 | 69.4% | 10.5% | 20.1% | 43.7% | Canvas, UnityEvent, CanvasRenderer, TextGenerator, Sprite |

Flexbox: 85.6% of bodies are pure layout or run on the small shim; ported and judged here: 50
tags, the layout core. The remaining glue is tweening and mesh modification.
External member surface (`refs --surface '*'`): Flexbox 149, Rust.UI 409, TMP 610, UnityEngine.UI 674
(CoreModule 404, UIElements 89, UIModule 76, TextRendering 52).

## Transpile assist (Roslyn syntax walk, 3 methods)
`tools/uioracle/transpile` (178 lines, syntax only) drafted `CalculateLengthValue`,
`FlexColumnsElement.LayoutHorizontalImpl`, `FlexElement.LayoutCrossAxis` + its local function.
Statements that survive verbatim in the final port: 80%, 40%, 16%, 66%.
- Right: every arithmetic expression keeps its order and parentheses; literals, casts, ternaries,
  Mathf names; `0f - x` is flagged for an IL check.
- Wrong or missing, and it is where the translation time went: `self` / arena access, `out`
  parameters, iteration over children while mutating the tree, overloads (`Mathf.Max` int vs float
  needs a semantic model), captured locals of local functions, `let` vs `let mut`.
- Verdict: **it does not beat direct LLM translation** here (the port took 6 minutes; its one bug,
  `neg`, is invisible to a syntax walk of the decompile too). Worth building instead, from IL:
  (1) a per-method hazard list (`neg`, `conv.i4`, `stackalloc`, statics, dictionary enumeration) for
  the translator; (2) an expression-shape lint: normalise the float expressions of the C# and the
  port and diff them (catches reordering without a vector). A draft may pay as scaffolding for
  3k-line methods (TMP `GenerateTextMesh`); untested.

## Extrapolation

Executable oracle with a small shim (same loop as here):
- **UnityEngine.UI layout**: LayoutGroup family, LayoutUtility, ContentSizeFitter, AspectRatioFitter,
  LayoutRebuilder order, CanvasScaler (Screen size / dpi as scenario inputs), Slider / Scrollbar /
  ScrollRect value math, Image / Text mesh generation into VertexHelper (sprite rect, border, pivot,
  pixelsPerUnit as scenario data).
- **TMP layout**: rich-text parsing, line breaking, `GenerateTextMesh`, preferred values, all managed.
  Input = a font asset's tables (glyph, face info, kerning) fed by the same field-by-name loader from
  rsf-assets output; static SDF atlases are data. It replaces this experiment's text stand-in.
- **Rust.UI**: style application and controls write to Graphic / TMP / CanvasGroup properties: the
  oracle output is the shim's property-write trace, not rects. VirtualScroll: rects.

Managed dependencies need no stand-in: load the real `UnityEngine.UI.dll` / `Unity.TextMeshPro.dll`
/ LeanTween on top of the core shim. Only the icall-shell modules do. At 400+ CoreModule members a
hand shim stops scaling: build an **icall-only overlay** (Cecil copy of the real module into `out/`,
managed bodies kept, each `InternalCall` routed to a stand-in), the way stepdiff overlays vanilla.
`mathcheck` already runs the install's managed Mathf under CoreCLR.

Native behaviour we must model, no oracle from DLLs: RectTransform (rect, corners, anchors: small,
needs real-client readings), Canvas (scale factor, sorting, batching: ours to design, judged by
pixels via the fidelity harness), CanvasRenderer (a sink), TextGenerator (legacy UI.Text: 21
referencing methods in UnityEngine.UI, 9 in Rust.UI), FontEngine / FreeType rasterising for dynamic
atlases (102 TMP member refs), Sprite packing, Material / shader state, Input and raycast cameras,
VideoPlayer. Client-only `Assembly-CSharp` panels stay Ghidra work (exp-managed-ui.md § 2).

Risk not retired: the oracle is the **server** DLL under CoreCLR, the target the client's IL2CPP
build of the same source; `#if SERVER` variants exist (seen once). Confirm one real-client capture per family.

## Fleet lane design (UI stack)

- **Queue**: `uioracle refs` over the four DLLs → methods ordered callees-first, classes grouped
  into families; status per family: `pure` / `transform` → ready, `glue` → needs a named shim
  capability or `Env` trait first. Row = family, C# files, shim members missing (`--surface`),
  scenario kind, hazards (IL list above).
- **Oracle kinds**: (1) `layout`: hierarchy in, rects out (this one; uGUI layout groups reuse the
  format with other `t`/`f`); (2) `mesh`: Graphic.OnPopulateMesh → vertex streams; (3) `text`: string
  + font tables + rect → glyph quads and preferred size; (4) `writes`: property-write trace of the
  shim for style / control logic; (5) `events`: scripted pointer events → state + write trace.
  A kind = a generator + a runner hook + a snapshot encoder in uioracle; the reflection field
  loader and float encoding are shared.
- **Agent loop**: take a family; `refs --surface` → extend shim or overlay until `run` loads it;
  write the generator from the family's serialized fields (`cover` must reach 100%); translate;
  `check.sh` until 0 differ; soak 5,000; mutation pass (≥1 kill per arithmetic statement class, or
  explain equivalence); commit port + ratchet vectors.
- **Gate (vector ratchet)**: `cargo test -p <crate> --test vectors` over
  `data/vectors/ui/<family>/*.jsonl` must stay 0 differ; a vector file may grow, never lose a `src`;
  `uioracle cover` 100% per family; per new game build: rerun `run` on the stored scenarios
  (`pre` is build-independent), diff `post`, re-port what moved (the ledger's `--since` idea).
- **Needed first** (owners outside this experiment): rsre client assembly list, so the 50 new
  `/// port:` tags resolve (`rsre ledger` reports them `no such method or type`; `porttags lint`
  will fail on them at merge: exp-managed-ui.md next step 1); a Taskfile entry; the icall overlay;
  real-client RectTransform readings; prefab → scenario export from rsf-assets.
