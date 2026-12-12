# UI port: managed UI code, judged by the install's own DLLs

The client's UI stack (Facepunch.Flexbox, Rust.UI, UnityEngine.UI, TextMeshPro) ships as managed DLLs
with real bodies. Each family is translated statement by statement into an engine-free crate and
checked bit for bit against the original DLL, which `tools/uioracle` runs over seeded scenarios.
How it was first measured: research/client/exp-ui-transpile.md.

Crates: `crates/rsf-flexbox` (Facepunch.Flexbox layout), `crates/rsf-ugui` (UnityEngine.UI layout,
CanvasScaler, Rust.UI's RustLayout). Both depend on rsf-unity only; no Bevy.

## Method
1. `uioracle refs --dll X --surface T,…` → what the family touches outside its DLL; `uioracle il
   T::M` for every method with a subtraction from zero or an int cast (§ Hazards).
2. A generator for the family's serialized fields (`uioracle cover` must report 0 uncovered).
3. `uioracle run` → vectors. An icall the family needs and the stand-in lacks fails by name
   (`icall not modelled: T::M`): add it to `tools/uioracle/native` and to § Native model.
4. Translate from `out/decomp/<build>/src/<assembly>/` with `/// port: Type.Method` tags. The
   decompile is never copied into a tracked file.
5. `sh tools/uioracle/check.sh <crate> [vectors] [src]` until 0 differ; soak 5,000 into `out/uioracle/`;
   mutation spot-check; commit the port with its ratchet vectors.

## Oracle
`sh tools/uioracle/run.sh <command>` (C#, .NET 9 + Cecil; install via `--managed`, `RUST_SERVER_DIR`
or `--build`; DLLs are loaded from the install, never copied). `uioracle` alone prints the commands:
`refs`, `il`, `gen --kind flex|ugui|rustui|scaler`, `run`, `cover`, `overlay`, `ported`.

### Overlay
UnityEngine's modules are managed shells around native calls. `uioracle` rewrites the install's
`UnityEngine.CoreModule` and `UIModule` with Cecil into `out/uioracle/overlay/<build>/` (rebuilt when
stale): every managed body is kept, every InternalCall gets a body that calls
`UiNative.Icalls.<Namespace_Type>__<Method>` (`tools/uioracle/native`) or throws naming itself.
`UnityEngine.UI.dll`, `Facepunch.Flexbox.dll`, `Rust.UI.dll` load unmodified. `uioracle overlay` lists
the modelled icalls. The one hand stand-in left is `shim/Unity.TextMeshPro` (`TMP_Text` on the real
`Graphic`, preferred size = one formula, layout callbacks off), until TMP itself is ported.

### Native model
Ours on both sides (`tools/uioracle/native`, mirrored by `rsf-ugui/src/native.rs` and
`rsf-flexbox/src/tree.rs`). **No DLL judges any of this**; each line needs a real-client reading
before it is called parity.

- Object model: GameObject / Component / Transform parent-child, `GetComponent*` in component order,
  `GetComponentInParent` (self first, inactive objects skipped, disabled components returned),
  `isActiveAndEnabled` = enabled && activeInHierarchy.
- RectTransform rect: size = sizeDelta + parentSize × (anchorMax − anchorMin), origin = −pivot × size.
  Position, rotation and world corners are not modelled.
- A setter that changes the rect (compared as bits) sends, synchronously: `OnRectTransformDimensionsChange`
  to the object's awake components (disabled ones too) when it is active, then
  `OnChildRectTransformDimensionsChange` to the parent's if `sendChildDimensionsChange`, then recurses
  into the children. Unity defers some of these to the end of the frame.
- Activation: per object, parents first; per component Awake, then OnEnable if enabled. `Start` before
  the first frame's canvas update. `SetActive` / `enabled` send OnEnable / OnDisable at once, pre-order.
- Frame = Start, coroutines waiting on `yield return null` (nothing else is supported), then
  `Canvas.ForceUpdateCanvases()`. Deactivating an object drops its coroutines. `Update` is not called.
- Canvas: `isRootCanvas` = no Canvas on an ancestor; `renderingDisplaySize`, `Screen.dpi` are scenario
  inputs; `scaleFactor` / `referencePixelsPerUnit` are plain stores. `RectOffset` = four ints.
- A logged message or exception drops the scenario (Unity would log and go on).
- Not modelled: re-parenting or sibling reordering of a live hierarchy (`OnTransformParentChanged`,
  `OnTransformChildrenChanged`), `Display.displays`, destroying one object.

## Oracle kinds
A kind = a generator, a runner hook and a snapshot encoder; the field-by-name loader, float encoding
and watchdog are shared. The scenario's `fn` selects it.

| `fn` | DLL entry | steps | record |
|---|---|---|---|
| `FlexElementBase.PerformLayout` | `PerformLayout` on every layout root per pass | root `size`, `dirty` nodes | per node: anchoredPosition, sizeDelta, preferred size (6 floats) + dirty + set-up flag |
| `LayoutRebuilder.Rebuild` | one frame per pass (`CanvasUpdateRegistry.PerformUpdate`) | `rt`, `active`, `enabled`, `dirty` (`MarkLayoutForRebuild`) | per node: anchoredPosition, sizeDelta, anchorMin, anchorMax, rect, `LayoutUtility` min / preferred / flexible (18 floats) + one enabled flag per component |
| `RustLayout.DoLayout` | as above, with Rust.UI's RustLayout among the uGUI components | as above | as above |
| `CanvasScaler.Handle` | OnEnable, then one frame per step | `screen`, `dpi`, fields, `enabled` | scaleFactor, referencePixelsPerUnit after enable and after each frame |

Planned kinds (none built): `mesh` (Graphic.OnPopulateMesh → vertex streams), `text` (TMP), `writes`
(property-write trace for style and control logic), `events` (scripted pointer events).

## Vectors
`data/vectors/ui/<family>/<fn>.jsonl`, one JSON object per line: `fn`, `src` (`gen:<seed>:<i>`),
`pre.nodes` (pre-order: `p` parent index, `rt` RectTransform values, `active`, and one component
inline or a list under `c`: `t` class, `f` serialized fields by C# name, omitted = the field
initializer, `enabled`, `text` for the TMP stand-in; a `RectTransform[]` field holds node indices),
`steps`, `post` (per pass, per node: floats as 8 hex digits each, then flags). Floats in `pre`: an
integral value as a number, else `"0x<bits>"`. Numbers and names only.

Tests: `cargo test -p rsf-flexbox --test vectors`, `cargo test -p rsf-ugui --test vectors` (0 differ
required; `RSF_UI_VECTORS` / `RSF_UI_RUST_VECTORS` / `RSF_UI_SCALER_VECTORS=<file>` replay another file,
`RSF_VECTORS=<src>` one scenario). Tracked files are the ratchets; soak sets are regenerated into
`out/uioracle/` (`gen --seed 7 --count 5000`). A ratchet may grow, never lose a `src`. Per new game
build: rerun `run` on the stored scenarios (`pre` is build-independent), diff `post`, re-port what moved.

## Hazards
- **IL `neg`**: ilspy prints `-x - y` as `0f - x - y`; they differ on a zero's sign. Read the IL.
- **float → int on NaN / overflow**: CoreCLR saturates, IL2CPP gives INT_MIN. The generators keep out
  of it (`[Min]` fields honoured; grid `m_ConstraintCount` ≥ 1, |cell + spacing| ≥ 0.5): unjudged there.
- **Float width**: the oracle is CoreCLR, strict f32 like IL2CPP. Ports use plain f32;
  `rsf_unity::mathf::lerp` is Mono-wide and wrong here.
- **`Math.Log` / `Math.Pow`** (CanvasScaler, match mode) come from the C runtime: bit-equal here
  (NaN results included) but not judged against IL2CPP's libm.
- **`List.Sort`** is unstable and differs between BCLs past 16 elements: the layout rebuild queue is
  ported with rsf-unity's `dotnet_sort`; scenarios have at most 12 nodes.
- **Statics**: a hung worker keeps mutating the DLL's statics; `run` restarts in a fresh process.
- **Server build variant**: the oracle runs the dedicated server's DLLs (`#if SERVER` exists: Flexbox's
  `IsServerEnvironment()` is true, so its queue is dead code there); the target is the client's IL2CPP
  build of the same source. One real-client capture per family is still owed.
- **Vanilla non-termination**: § Flexbox guard.

## Flexbox guard
`FlexElement.LayoutMainAxis`'s grow/shrink loop never exits when a child with localScale > 1 sits
within 1 ULP of its limit (3 of 7,500 scenarios; tracked: `FlexElement.LayoutMainAxis.hang.jsonl`).
The real client would freeze there too. Policy: `Tree::new` is faithful and hangs (oracle tests);
the client uses `Tree::with_main_axis_pass_cap(text, cap)`, which leaves the loop at a pass that
changed nothing (provably infinite, so no layout vanilla finishes is altered) or after `cap` passes
(backstop for a cycle), and counts either in `guard_trips`. A cap alone is not transparent: the soak
holds layouts vanilla finishes after 13,133,445 passes. Tests use cap 2^26.

## Gate
- Mutations (textual, one at a time; ratchet / soak kills): Flexbox 8 → 5 / 6; uGUI + scaler 15 →
  10 / 11; RustLayout 15 → 11 / 11. Survivors are equivalent on the reachable domain except two
  weak spots: grid cell-offset distribution (3 of 5,000 soak scenarios, 0 of the ratchet) and
  RustLayout's `padding + size + padding` association (no scenario separates it).
- `uioracle cover <vectors>`: every serialized leaf set, every bool and enum value used.

## Coverage
Regenerate: `sh tools/uioracle/run.sh ported crates/rsf-flexbox/src crates/rsf-ugui/src [--unresolved]`.
Vector counts: the tests print them.

| DLL | methods with a body | ported (`/// port:` tags) | share |
|---|---|---|---|
| Facepunch.Flexbox | 181 | 35 | 19.3% |
| Rust.UI | 611 | 14 | 2.3% |
| UnityEngine.UI | 1906 | 76 | 4.0% |
| Unity.TextMeshPro | 1693 | 0 | 0.0% |
| UnityEngine.CoreModule | 11531 | 10 | 0.1% |

Ported: Flexbox FlexElementBase / FlexElement / FlexColumnsElement / FlexAspectRatio / FlexText's
IFlexNode half / FlexLayoutManager's queue (unjudged: dead in the server DLL); uGUI LayoutUtility,
LayoutRebuilder, the layout queue of CanvasUpdateRegistry, LayoutGroup, Horizontal / Vertical /
GridLayoutGroup, LayoutElement, ContentSizeFitter, AspectRatioFitter, CanvasScaler; Rust.UI RustLayout
and RectTransformEx.SetSize / SetWidth / SetHeight; CoreModule's managed RectTransform helpers.
Ported without a vector: `CanvasScaler.set_referenceResolution` (scenarios set the field), the
`targetDisplay > 0` branch, AspectRatioFitter on a root canvas object.

Next: RustLayoutOrder (needs sibling reordering in the native model), ScrollRect / Slider / Scrollbar
value math, LayoutGroup under ScrollRect, the `writes` kind for RustButton / RustToggle / RustText
style state, Flexbox FlexTransition / FlexGraphicTransform, TMP.
