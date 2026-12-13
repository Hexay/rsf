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
`refs`, `il`, `gen --kind <kind>`, `run`, `cover`, `overlay`, `icalls <Type>` (the stand-in signature
each InternalCall of a Unity type needs), `ported`. `sh tools/uioracle/vectors.sh <kind> <seed> <count>
[stem]` = gen + run into `out/uioracle/<stem>-v.jsonl`.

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
- Position (`native/Space.cs`, `rsf-ugui/src/space.rs`): localPosition = anchoredPosition + the anchor
  reference point (parent rect origin + parent size × (anchorMin + (anchorMax − anchorMin) × pivot));
  world matrices are translation + scale only (world position = parent position + parent scale ×
  local). No rotation; z is stored and never used.
- A setter that changes the rect (compared as bits) sends, synchronously: `OnRectTransformDimensionsChange`
  to the object's awake components (disabled ones too) when it is active, then
  `OnChildRectTransformDimensionsChange` to the parent's if `sendChildDimensionsChange`, then recurses
  into the children. Unity defers some of these to the end of the frame.
- Activation: per object, parents first; per component Awake, then OnEnable if enabled. `Start` before
  the first frame's canvas update. `SetActive` / `enabled` send OnEnable / OnDisable at once, pre-order.
- Frame = Start, coroutines waiting on `yield return null` (nothing else is supported; stepped in the
  order started, `StartCoroutine` runs to the first yield at once, `StopCoroutine` also reaches a
  routine the frame has not stepped yet), `LateUpdate` (pre-order over the roots in creation order,
  components in order, only enabled-and-started ones), then `Canvas.ForceUpdateCanvases()`.
  Deactivating an object drops its coroutines; disabling a component does not. `Update` is not called.
- `Time.unscaledDeltaTime` is a scenario input (`dt`); `Application.isPlaying` is true.
- CanvasGroup: `interactable` / `ignoreParentGroups` / `alpha` / `blocksRaycasts` are plain stores. A
  write that changes one, or `enabled` flipped, on a live active object sends `OnCanvasGroupChanged`
  to every awake component of that object and of each active object under it, pre-order.
- CanvasRenderer: `GetColor` / `SetColor` are a store (white at first, kept across `Clear`); cull is
  false; mesh, material and texture setters are dropped. `Texture2D.whiteTexture` is a fresh 4×4,
  the default canvas material null, `pixelPerfect` / `overrideSorting` false, `subMeshCount` 1.
- Canvas: `isRootCanvas` = no Canvas on an ancestor; `renderingDisplaySize`, `Screen.dpi` are scenario
  inputs; `scaleFactor` / `referencePixelsPerUnit` are plain stores. `RectOffset` = four ints.
- A logged message or exception drops the scenario (Unity would log and go on).
- `SetSiblingIndex` (clamped; nothing if unchanged): `OnTransformChildrenChanged` to the parent's awake
  components when the parent is active.
- `SetParent(p, false)` (a cycle is refused): `OnBeforeTransformParentChanged` down the subtree, relink
  as last child, activation or deactivation if activeInHierarchy changed, `OnTransformParentChanged`
  down the subtree, `OnTransformChildrenChanged` to the old then the new parent, then the rect update.
- `Transform.Find(name)` = the first direct child of that name (a node's `name`, "" by default); a
  path throws. `AddComponent` on a live active object awakes and enables at once.
  `ScriptableObject.CreateInstance` runs the constructor. `StopCoroutine(Coroutine)` finds the routine
  by its handle.
- Write trace (`World.Trace`, `Ui::writes`): every `SetActive`, `anchorMin`, `anchorMax`, `sizeDelta`
  call in order, changed or not; the `writes` kind reads it.
- TMP stand-in (`shim/Unity.TextMeshPro`, `rust_text.rs`) for controls that only style or measure a
  text: `text` / `color` / `margin` are stores behind the original guards, each call traced;
  the scenario gives a natural width `w`, a line height `h` and the font's `normalSpacingOffset` `s`;
  `GetPreferredValues(text, width, height)` = (min(w, width), h × ceil(w / that)), one line if that
  is ≤ 0. rsf-tmp replaces it when RustText is wired to real layout.
- Sprite / Texture (`native/Icalls.Sprite.cs`, `sprite.rs`): every metric is a stored scenario input
  (rect, border, pivot, pixelsPerUnit, packed, texture, the `DataUtility` outer / inner UVs and
  padding; a texture's size, texelSize, wrap mode); nothing is derived. A graphic without a texture
  reads `whiteTexture` (texel = 1 / size).
- UIVertex streams: reading a mesh back as a triangle list gives one vertex per index; adding a
  triangle list writes each vertex with indices 0, 1, 2, …, sharing none (what Shadow / Outline see).
- Clipping (`native/Icalls.Clip.cs`, `clip_rects.rs`): a CanvasRenderer's rect clipping, softness and
  cull are stores, with call counts; `hasMoved` is a scenario input (`moved`);
  `GetComponentsInChildren` (list form) is depth first, the object's own first, an inactive subtree
  skipped unless asked for; `rootCanvas` = the outermost Canvas, enabled or not;
  `InverseTransformPoint` = the affine inverse of the translation + scale world matrix.
- Not modelled: `worldPositionStays`, rotation, `Update`, scaled time, `Display.displays`, destroying
  one object, EventSystem (`current` is null), Animator, sprite meshes, what a CanvasRenderer draws.

## Oracle kinds
A kind = a generator, a runner hook and a snapshot encoder; the field-by-name loader, float encoding
and watchdog are shared. The scenario's `fn` selects it.

| `fn` | DLL entry | steps | record |
|---|---|---|---|
| `FlexElementBase.PerformLayout` | `PerformLayout` on every layout root per pass | root `size`, `dirty` nodes | per node: anchoredPosition, sizeDelta, preferred size (6 floats) + dirty + set-up flag |
| `LayoutRebuilder.Rebuild` | one frame per pass (`CanvasUpdateRegistry.PerformUpdate`) | `rt`, `active`, `enabled`, `sibling`, `parent`, `dirty` (`MarkLayoutForRebuild`) | per node: anchoredPosition, sizeDelta, anchorMin, anchorMax, rect, `LayoutUtility` min / preferred / flexible (18 floats) + one enabled flag per component |
| `RustLayout.DoLayout` | as above, with Rust.UI's RustLayout among the uGUI components | as above | as above |
| `CanvasScaler.Handle` | OnEnable, then one frame per step | `screen`, `dpi`, fields, `enabled` | scaleFactor, referencePixelsPerUnit after enable and after each frame |
| `RustLayoutOrder.ApplyOrder` | as above, RustLayoutOrder beside a RustLayout (`Order` = node indices, -1 = empty slot) | as above | as above |
| `Slider.Set` | Slider / Scrollbar / Toggle / ToggleGroup among the uGUI components | as above + `ops` `[node, component, member, arg]`: a property write or a call | the node records, one state per control (Slider: m_Value, value, normalizedValue; Scrollbar: m_Value, value, size, steps; Toggle: isOn; ToggleGroup: AnyTogglesOn, registered count), then the `onValueChanged` calls since the last pass, in order |
| `ScrollRect.InternalCalculateOffset` | static methods called directly: `pre.calls` `{m, a, i}` (`offset`, `adjust`, `bounds`, `rubber`, `damp`) | none | per call: the result and every ref argument written |
| `ScrollRect.LateUpdate` | one ScrollRect among scrollbars and layout components; `pre.statics` = its static tuning fields | the control step + `dt` (`pre.dt` for the first frame); op `OnScroll` takes a scroll delta | the node records, one state per ScrollRect (velocity, content / view bounds, previous position, slider extents, 5 flags) and Scrollbar, every node's activeSelf, the `onValueChanged` calls |
| `Selectable.DoStateTransition` | Selectable / Button tinting an Image under a Canvas and CanvasGroups (a component's `set` = property writes at build) | as above; `dt` is set before the step's changes (a coroutine an op starts reads it); ops: pointer / select / submit handlers, property writes, `CrossFadeColor` / `CrossFadeAlpha` | the node records, per Graphic the canvas renderer's colour, per Selectable isPointerInside / isPointerDown / hasSelection / m_GroupsAllowInteraction / IsInteractable / currentSelectionState, the Button clicks |
| `RustControl.ApplyStyles` | Rust.UI's RustButton / RustToggle / RustSlider / RustWrapper / RustStyler over `pre.styles` (StyleAssets, referenced by index), Images, UIGradients and the TMP stand-in | as `Selectable…`; ops: pointer handlers, the controls' methods and properties, style swaps, the static `IsDragging`, graphic `color`, `SetIcon` | the node records, one state per declared component (control: CurrentState, RustToggle.Value, RustSlider's value pair; text: colour + margin; Image: colour + fillAmount), every node's activeSelf, then the write trace: native writes, text setter calls, the controls' events, and after each op and frame the Graphic colours / fill amounts and UIGradient values that changed |
| `Graphic.DoMeshGeneration` | `DoMeshGeneration` called directly on every Graphic (Image of every type and fill, RawImage, a sprite-less graphic) with its Shadow / Outline / PositionAsUV1 modifiers; `pre.textures` / `pre.sprites` = metric tables fields name by index | the uGUI step + `ops` (property writes); no frame runs | per Graphic the static VertexHelper read back stream by stream, then one state per Image and Shadow. A mesh past 400 vertices, or a logged tile-limit error, drops the scenario |
| `RectMask2D.PerformClipping` | `ClipperRegistry.Cull` once per pass over RectMask2Ds (nested, padded, soft), Images and CanvasGroups under canvases; no frame, no rebuild | `rt` (`localScale` too), `enabled`, `ops` (padding, softness, alpha, maskable, `UpdateClipSoftness`), `moved` | per mask: canvas rect, root canvas rect, last clip rect, softness, cached clippers; per graphic: parent mask, the clip rect and softness its renderer was told, clip calls and culls in the pass, root canvas rect |

Generator kinds: `flex`, `ugui`, `grid` (constrained grids), `hier` (sibling / parent steps), `rustui`,
`rustpad` (padding + fractional sizes), `order`, `scaler`, `control`, `call`, `scroll`, `select`,
`selval` (`select` with Toggle + its graphic / Slider / Scrollbar as the Selectable; a Toggle's state
ends with isOn, its `onValueChanged` joins the clicks), `writes`, `mesh`, `clip`;
`src` = `gen-<kind>:<seed>:<i>` (`gen:` for the first four built).

Planned kinds (none built): `events` (scripted pointer events through an EventSystem: drags,
navigation, selection).

## Vectors
`data/vectors/ui/<family>/<fn>.jsonl`, one JSON object per line: `fn`, `src`,
`pre.nodes` (pre-order: `p` parent index, `rt` RectTransform values, `active`, and one component
inline or a list under `c`: `t` class, `f` serialized fields by C# name, omitted = the field
initializer, `enabled`, `text` for the TMP stand-in; a RectTransform reference = a node index, -1 =
none; a component reference = `[node, component index]`),
`steps`, `post` (per pass, per node: floats as 8 hex digits each, then flags). Floats in `pre`: an
integral value as a number, else `"0x<bits>"`. Numbers and names only.

Tests: `cargo test -p rsf-flexbox --test vectors`, `cargo test -p rsf-ugui --test vectors` (0 differ
required; `RSF_UI_VECTORS` / `RSF_UI_RUST_VECTORS` / `RSF_UI_ORDER_VECTORS` / `RSF_UI_SCALER_VECTORS` /
`RSF_UI_CONTROL_VECTORS` / `RSF_UI_CALL_VECTORS` / `RSF_UI_SCROLL_VECTORS` / `RSF_UI_SELECT_VECTORS` /
`RSF_UI_WRITES_VECTORS` / `RSF_UI_MESH_VECTORS` / `RSF_UI_CLIP_VECTORS=<file>`
replay another file,
`RSF_VECTORS=<src>` one scenario). Tracked files are the ratchets; soak sets are regenerated into
`out/uioracle/` (`gen --seed 7 --count 5000`). A ratchet may grow, never lose a `src`. Per new game
build: rerun `run` on the stored scenarios (`pre` is build-independent), diff `post`, re-port what moved.

## Hazards
- **IL `neg`**: ilspy prints `-x - y` as `0f - x - y`; they differ on a zero's sign. Read the IL.
- **float → int on NaN / overflow**: CoreCLR saturates, IL2CPP gives INT_MIN. The generators keep out
  of it (`[Min]` fields honoured; grid `m_ConstraintCount` ≥ 1, |cell + spacing| ≥ 0.5): unjudged there.
- **Float width**: the oracle is CoreCLR, strict f32 like IL2CPP. Ports use plain f32;
  `rsf_unity::mathf::lerp` / `inverse_lerp` / `smooth_damp` are Mono-wide and wrong here.
- **`Mathf.Round`** rounds halves to even (through double). **`SetPropertyUtility.SetStruct`** compares
  with `Equals`: NaN equals NaN.
- **Control values are stored unclamped** (Slider `m_Value` from a scene, Scrollbar `m_Value` always);
  the getters clamp. A ToggleGroup that is disabled registers toggles but enforces nothing.
- **`Math.Log` / `Math.Pow`** (CanvasScaler, match mode) come from the C runtime: bit-equal here
  (NaN results included) but not judged against IL2CPP's libm.
- **`List.Sort`** is unstable and differs between BCLs past 16 elements: the layout rebuild queue is
  ported with rsf-unity's `dotnet_sort`; scenarios have at most 12 nodes.
- **Statics**: a hung worker keeps mutating the DLL's statics; `run` restarts in a fresh process.
- **Server build variant**: the oracle runs the dedicated server's DLLs (`#if SERVER` exists: Flexbox's
  `IsServerEnvironment()` is true, so its queue is dead code there); the target is the client's IL2CPP
  build of the same source. One real-client capture per family is still owed.
- **Vanilla non-termination**: § Flexbox guard. A ScrollRect whose content is its own ancestor recurses
  without end in expand mode (`SetLayoutHorizontal` → `ForceRebuildLayoutImmediate(content)`); the
  generator never names the root as content.
- **UnityEngine.UI.dll is Facepunch's build**: ScrollRect carries static tuning (`GlobalSensitivity`,
  `ScrollSpeed`, `ScrollDecay`, `ScrollMaxVelocity`; `m_ScrollSensitivity` is read by nothing) and a
  wheel-velocity decay path stock uGUI lacks. Read the decompile, not Unity's source.
- **ScrollRect**: a null content throws in `SetNormalizedPosition` and in expand-mode layout (the
  oracle drops those scenarios); `UpdateBounds`' Clamped branch only writes locals; `Scrollbar`
  dragging and `OnDrag` are not ported (`events` kind).
- **`Color ==`** is approximate (squared distance < 9.9999994e-11), **`Color.Equals`** exact with NaN
  equal to NaN: `CrossFadeColor` uses the second, `ColorBlock.Equals` the first.
- **`TweenRunner.m_Tween`** outlives its coroutine; a tween started on an inactive object jumps to its
  end value; `Selectable.OnEnable` / `OnDisable` are guarded by `m_EnableCalled`, not by Unity.
- **Which compare guards a setter**: `Graphic.color` exact per channel (`SetColor`); TMP `color` /
  `margin` and UIGradient `color1` / `color2` the approximate `==`; UIGradient `offset`
  `Mathf.Approximately`; `Image.fillAmount` `SetStruct` of the clamped value.
- **Rust.UI quirks, ported as they are**: `RustToggle.ApplyStyles` lays TextOff out from TextOn's
  anchorMin; `RustButton.SetToggleVisualOn` does `CurrentState &= Pressed`; `RustButton.ApplyStyle`
  writes the gradient offset twice; a RustToggle without `StyleOff`, or a control without styles,
  throws (the oracle drops those scenarios).
- **Unjudged in Rust.UI's controls**: `StyleAsset.Tween` and FlexTransition (LeanTween, in
  Facepunch.UnityEngine: not ported); RustSlider's drag (screen → local point) and number input,
  RustInput, RustOption; `Scrollbar.OnPointerDown` (click-repeat coroutine on `WaitForEndOfFrame`);
  Slider's drag once a handle or fill container exists.

## Flexbox guard
`FlexElement.LayoutMainAxis`'s grow/shrink loop never exits when a child with localScale > 1 sits
within 1 ULP of its limit (3 of 7,500 scenarios; tracked: `FlexElement.LayoutMainAxis.hang.jsonl`).
The real client would freeze there too. Policy: `Tree::new` is faithful and hangs (oracle tests);
the client uses `Tree::with_main_axis_pass_cap(text, cap)`, which leaves the loop at a pass that
changed nothing (provably infinite, so no layout vanilla finishes is altered) or after `cap` passes
(backstop for a cycle), and counts either in `guard_trips`. A cap alone is not transparent: the soak
holds layouts vanilla finishes after 13,133,445 passes. Tests use cap 2^26.

## Gate
- Mutations: `py -3 tools/uioracle/mutate.py tools/uioracle/mutations/<list>.tsv [--test <filter>]
  [--show] [ENV=value…]` applies each line (crate, file, old, new; old must occur once) alone and
  counts it killed when the vector tests fail or run past 240 s (a loop that no longer ends);
  `--show` prints the scenarios that kill. Every listed
  mutation is killed by the tracked vectors (`grid`, `rust_layout`, `hierarchy`, `controls`, `calls`,
  `scroll`, `select`, `writes`, `mesh`, `clip`); in a line `\n` is a line break and a missing new text deletes;
  a mutation proven equivalent is a `#` line with the reason. A survivor is closed with generator
  weight first, then with the soak scenarios `--show` names, appended to the ratchet.
- Older, untracked runs (ratchet / soak kills): Flexbox 8 → 5 / 6; uGUI + scaler 15 → 10 / 11;
  survivors equivalent on the reachable domain.
- A mutation run that is killed leaves its mutation in the source file: check `git diff` (or rerun
  the list: the mutated line "occurs 0 times") before trusting a tree an interrupted run touched.
- `uioracle cover <vectors>`: every serialized leaf set, every bool and enum value used.

## Coverage
Regenerate: `sh tools/uioracle/run.sh ported crates/rsf-flexbox/src crates/rsf-ugui/src [--unresolved]`.
Vector counts: the tests print them.

| DLL | methods with a body | ported (`/// port:` tags) | share |
|---|---|---|---|
| Facepunch.Flexbox | 181 | 35 | 19.3% |
| Rust.UI | 611 | 75 | 12.3% |
| UnityEngine.UI | 1906 | 287 | 15.1% |
| Unity.TextMeshPro | 1693 | 0 | 0.0% |
| UnityEngine.CoreModule | 11531 | 36 | 0.3% |

Ported: Flexbox FlexElementBase / FlexElement / FlexColumnsElement / FlexAspectRatio / FlexText's
IFlexNode half / FlexLayoutManager's queue (unjudged: dead in the server DLL); uGUI LayoutUtility,
LayoutRebuilder, the layout queue of CanvasUpdateRegistry, LayoutGroup, Horizontal / Vertical /
GridLayoutGroup, LayoutElement, ContentSizeFitter, AspectRatioFitter, CanvasScaler, Slider, Scrollbar,
Toggle, ToggleGroup (value, visuals' anchors, event order, Selectable's state, Toggle's graphic fade
and click; no drag), ScrollRect (statics; bounds, LateUpdate, wheel, normalized position, scrollbar
coupling / visibility / viewport expand, its layout and canvas-element sides; no drag), Selectable
(pointer / select handlers, CanvasGroup interactability, ColorTint through `Graphic.CrossFadeColor`;
no navigation, no EventSystem, SpriteSwap / Animation change nothing), Button (click, submit and its
coroutine), ColorBlock, ColorTween and TweenRunner's coroutine, `Graphic.color`, Image (properties,
layout values, simple / sliced / tiled / filled meshes; no sprite mesh), RawImage's quad, VertexHelper,
Shadow / Outline / PositionAsUV1, `Graphic.DoMeshGeneration`, RectMask2D + MaskableGraphic clipping
and culling, MaskUtilities' rect-mask lookups, `Clipping.FindCullAndClipWorldRect`; Rust.UI
RustLayout, RustLayoutOrder, RectTransformEx.SetSize / SetWidth / SetHeight / DoAutoLayout,
RustControl, StyleAsset / StyleColorSet, RustButton, RustToggle, RustSlider (value half), RustWrapper,
RustStyler, RustText's auto-size, RustIcon; UIGradient's setters (Coffee.UIEffects); CoreModule's managed RectTransform helpers
(corners, local / world matrices included), Bounds, Vector / Color equality and `Color.Lerp`,
`Mathf.SmoothDamp`.
Ported without a vector: `CanvasScaler.set_referenceResolution` (scenarios set the field), the
`targetDisplay > 0` branch, AspectRatioFitter on a root canvas object, Image's tile-limit branch (the
oracle drops a scenario that logs).
Standing apart from the tree: the mesh functions take a `GraphicGeometry` and `Clipping` keeps its
own side table by node; neither is a `Kind` yet (§ Next 1).

## TextMeshPro scope
Unity.TextMeshPro has no InternalCall of its own; layout is managed end to end, so it is portable and
judgeable with static atlases. Size (decompiled lines): `GenerateTextMesh` ≈ 1,800, `ValidateHtmlTag`
≈ 1,200 (88 tags, hashed inline), `CalculatePreferredValues` ≈ 600 (a second copy of the layout loop),
`SetArraySizes` ≈ 370, `PopulateTextProcessingArray` ≈ 280; ≈ 8,500 lines for the whole text path.

- Inputs per scenario: TMP_FontAsset (face info, glyph / character / feature tables, weight table,
  atlas size and padding), TMP_Settings (line-breaking leading / following tables), the material's
  `_GradientScale` / `_ScaleRatioA` family. rsf-assets reads these generically through type trees;
  gaps: TMP_Settings sits in tree-less `resources.assets`, material keywords are dropped, no typed
  FontAsset reader.
- Oracle needs: the overlay extended to the TextCore / TextRendering modules, stand-ins for the
  Material property bag, `Shader.PropertyToID`, `Resources.Load("TMP Settings")`, `TextAsset.text`,
  Mesh and CanvasRenderer stores, `lossyScale`; a fresh process per scenario (statics leak).
- Unjudgeable from the server DLL: `<sprite>` and `<style>` (stripped there). Dynamic atlases
  (`FontEngine.*`) stay native. ~22 sites use the BCL's Unicode tables.
- Order, smallest first: tag hash + char utils, the stacks, text → processing array, padding / ratios,
  font-asset tables, tag parser, preferred size, layout, vertices; RTL last. RustText, RustIcon and
  FlexText subclass TextMeshProUGUI, so every text-bearing Rust.UI control waits on preferred size.

## Next
1. Graphic in the tree: Image / RawImage / effects and RectMask2D as `Kind`s; SetVerticesDirty /
   SetMaterialDirty / SetLayoutDirty from the setters, the graphic rebuild queue of
   CanvasUpdateRegistry, GraphicRegistry, Graphic as a layout dirtier (it marks its rect for rebuild
   on enable / disable / resize: the `select` and `writes` generators keep graphics out of layout
   groups), clipping run by the frame (`ClipperRegistry.Cull` after the rebuilds), Image's layout
   values in `LayoutUtility`. A `frame` variant of the `mesh` kind judges it: meshes after a frame,
   not after a direct call. Then Mask (stencil material: a store) and the sprite-mesh path.
2. LeanTween (Facepunch.UnityEngine; its update loop is managed), then `StyleAsset.Tween` and
   FlexTransition on top of it. FlexGraphicTransform is a mesh modifier over `Matrix4x4.TRS` /
   `Quaternion.Euler` / `inverse`, all native: port it against rsf-unity's matrices and state it
   as a model, or judge only its unrotated case.
3. `events` kind: EventSystem selection, navigation (`FindSelectable`), ScrollRect / Scrollbar /
   Slider / RustSlider drags (screen → local point), Scrollbar's click repeat, RustInput / RustOption;
   two ScrollRects on one scrollbar (the two `scroll` mutations parked as unobservable need it).
4. RustText on rsf-tmp's preferred values in place of the stand-in; TMP, in the order above.
