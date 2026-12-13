# UI port: managed UI code, judged by the install's own DLLs

The client's UI stack (Facepunch.Flexbox, Rust.UI, UnityEngine.UI, TextMeshPro) ships as managed DLLs
with real bodies. Each family is translated statement by statement into an engine-free crate and
checked bit for bit against the original DLL, which `tools/uioracle` runs over seeded scenarios.
How it was first measured: research/client/exp-ui-transpile.md.

Crates: `crates/rsf-flexbox` (Facepunch.Flexbox), `crates/rsf-ugui` (UnityEngine.UI, Rust.UI),
`crates/rsf-leantween` (LeanTween), `crates/rsf-uiload` (the install's UI prefabs into those trees;
§ Prefab census). No Bevy.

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
  Deactivating an object drops its coroutines; disabling a component does not. The only `Update` is
  the one a kind registers (LeanTween's, after Start); routines on `WaitForEndOfFrame` step after
  the canvas update.
- `Time.unscaledDeltaTime` (`dt`), `Time.deltaTime` (`sdt`, else `dt`) are scenario inputs;
  `Time.frameCount` counts frames; `Application.isPlaying` is true.
- CanvasGroup: `interactable` / `ignoreParentGroups` / `alpha` / `blocksRaycasts` are plain stores. A
  write that changes one, or `enabled` flipped, on a live active object sends `OnCanvasGroupChanged`
  to every awake component of that object and of each active object under it, pre-order.
- CanvasRenderer (`native/Icalls.Renderer.cs`): `GetColor` / `SetColor` are a store (white at first,
  kept across `Clear`); cull, the mesh, material, texture, pop material and pop count are stores with
  call counts (`Clear` empties them); no secondary textures. `Texture2D.whiteTexture` is a fresh 4×4;
  the default canvas material is null except in the `mask` kind; `pixelPerfect` / `overrideSorting`
  false, `subMeshCount` 1.
- Material: a stencil material is its values (id, op, compare, read / write mask, colour mask) and the
  base it came from; StencilMaterial's list and reference counts are not observable; `Object.Destroy`
  of one does nothing; `mainTexture` reads `_MainTex`.
- Events (`native/Icalls.Events.cs`, `event_system.rs`, `screen.rs`): no input module runs; a screen
  point is a world point (overlay canvas, no camera); `Transform.rotation` is the identity;
  `Screen.fullScreen` is false.
- LeanTween's host (`native/Icalls.Tween.cs`, `lean_tween.rs`): `localPosition`, `localScale`,
  `anchoredPosition3D`, `sizeDelta` and `CanvasGroup.alpha` as this model stores them; 
  `AnimationCurve.Evaluate` mirrors rsf-farm's curve (judged against the server's native player).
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
- Not modelled: `worldPositionStays`, rotation, `Display.displays`, destroying one object, input
  modules and raycasts, Animator, sprite meshes, what a CanvasRenderer draws.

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

| `Graphic.Rebuild` | one frame per pass: the graphic rebuild queue, then `ClipperRegistry.Cull`, over Images / RawImages / effects / RectMask2Ds / CanvasGroups in layout groups under canvases | the uGUI step + `ops` (every Image / RawImage / Shadow / mask property, `SetAllDirty`, `SetVerticesDirty`, …), `moved` | the node records; per Graphic the mesh, material, texture, colour, cull and clip its renderer holds, with the call counts of the pass; the queue |
| `Mask.GetModifiedMaterial` | as above, with Masks (nested, on and off, `showMaskGraphic`) and a default canvas material that carries the stencil properties | as above | as above, the material as its stencil values (id, op, compare, read / write mask, colour mask), the pop material, pop count and instruction |
| `Prefab.Layout` | a UI prefab of the install, as rsf-uiload exports it (`tools/uioracle/prefab.sh`), at four screens; its Flexbox parts as `FlexElementBase.PerformLayout` scenarios | `screen` | the node records after layout. Never tracked: the scenarios hold the install's values |
| `LeanTween.linear` | LeanTween's static easing functions called directly: `pre.calls` `{m, a}` | none | per call: the result |
| `LeanTween.update` | LeanTween (`max` tweens) stepped a frame at a time over transforms and CanvasGroups; `pre.cbs` = what each callback does when called (start, cancel, set) | `dt`, `sdt` (`Time.deltaTime`), `ops`: start (every ported tween), the LTDescr setters, cancel / pause / resume, queries | the statics, every searched descr field by field, each node's tweened values, then the callbacks and query results in call order |
| `RustButton.ApplyStyle` | the `writes` scenes with `StyleAsset.Tween` / `Transition` set | as `RustControl…` + `sdt` | as `RustControl…` |
| `FlexTransition.SwitchState` | FlexTransitions on objects of their own over a flex scene, then LeanTween's update, then the flex pass | `dt`, `sdt`, the flex step, `ops` (`SwitchState`, `ToggleState`, `PlayOneOff`, `enabled`, `GetTransitionTime`) | the flex records; per node the scale, a FlexElement's tweened fields, a FlexText's colour; per transition its state and pending count; LeanTween's search bound and running count |
| `EventSystem.SetSelectedGameObject` | scripted events through the DLL's EventSystem and ExecuteEvents (no input module: an op builds the event data and sends it), over Selectables of every kind, probes that re-enter, CanvasGroups; generator `nav` = navigation over a loose grid | the uGUI step + `ops` (`select`, `exec:<handler>`, `up:<handler>`, `FindSelectable*`, property writes, `current`) | the node records, one state per Graphic / Selectable / ScrollRect / EventSystem, the static selectable list, what the probes and queries saw |
| `ScrollRect.OnDrag` | pointer handlers with screen positions on ScrollRects (two on one scrollbar at times), Sliders and Scrollbars: press, drag, release, wheel, click repeat | as above | as above |

Generator kinds: `flex`, `ugui`, `grid` (constrained grids), `hier` (sibling / parent steps), `rustui`,
`rustpad` (padding + fractional sizes), `order`, `scaler`, `control`, `call`, `scroll`, `select`,
`selval` (`select` with Toggle + its graphic / Slider / Scrollbar as the Selectable; a Toggle's state
ends with isOn, its `onValueChanged` joins the clicks), `writes`, `mesh`, `clip`, `graphic`, `mask`,
`ease`, `tween`, `wtween`, `transition`, `events`, `nav`, `drag`;
`src` = `gen-<kind>:<seed>:<i>` (`gen:` for the first four built).

## Vectors
`data/vectors/ui/<family>/<fn>.jsonl`, one JSON object per line: `fn`, `src`,
`pre.nodes` (pre-order: `p` parent index, `rt` RectTransform values, `active`, and one component
inline or a list under `c`: `t` class, `f` serialized fields by C# name, omitted = the field
initializer, `enabled`, `text` for the TMP stand-in; a RectTransform reference = a node index, -1 =
none; a component reference = `[node, component index]`),
`steps`, `post` (per pass, per node: floats as 8 hex digits each, then flags). Floats in `pre`: an
integral value as a number, else `"0x<bits>"`. Numbers and names only.

Tests: `cargo test -p <crate> --test vectors` for rsf-flexbox, rsf-leantween, rsf-ugui, rsf-uiload
(0 differ required; each test's `RSF_UI_*_VECTORS=<file>`, named in its `tests/vectors.rs`, replays
another file,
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
  oracle drops those scenarios); `UpdateBounds`' Clamped branch only writes locals.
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
- **Unjudged in Rust.UI's controls**: RustSlider's number input, RustInput (TMP_InputField),
  RustOption; FlexTransition on an Image, CanvasGroup, Transform or FlexGraphicTransform, `PlayPop`.
- **LeanTween**: an `onStart` that cancels its own tween and starts another gets the same slot, and
  the frame goes on easing the new tween on the new object; with no restart the original throws.
  `x * x * x` is one product commuted, not a rounding hazard; easeOutBounce's thresholds are.
- **Facepunch's LayoutGroup** marks itself on `OnChildRectTransformDimensionsChange`; stock uGUI
  does not.
- **CanvasGroup.alpha's guard** is the stand-in's `Equals` (NaN equals NaN); unjudged against Unity.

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
  `scroll`, `select`, `writes`, `mesh`, `clip`, `graphic`, `mask`, `prefab` (against
  `out/uiload`), `ease`, `tween`, `wtween`, `transition`, `events`, `drag`, `rustdrag`); in a line `\n` is a line break and a missing new text deletes;
  a mutation proven equivalent, or parked because no soak scenario observes it, is a `#` line with
  the reason. A survivor is closed with generator
  weight first, then with the soak scenarios `--show` names, appended to the ratchet.
- Older, untracked runs (ratchet / soak kills): Flexbox 8 → 5 / 6; uGUI + scaler 15 → 10 / 11;
  survivors equivalent on the reachable domain.
- A mutation run that is killed leaves its mutation in the source file: check `git diff` (or rerun
  the list: the mutated line "occurs 0 times") before trusting a tree an interrupted run touched.
- `uioracle cover <vectors>`: every serialized leaf set, every bool and enum value used.

## Coverage
Regenerate: `sh tools/uioracle/run.sh ported crates/rsf-flexbox/src crates/rsf-ugui/src crates/rsf-leantween/src crates/rsf-tmp/src [--unresolved]`.
Vector counts: the tests print them.

| DLL | methods with a body | ported (`/// port:` tags) | share |
|---|---|---|---|
| Facepunch.Flexbox | 181 | 45 | 24.9% |
| Rust.UI | 611 | 80 | 13.1% |
| UnityEngine.UI | 1906 | 399 | 20.9% |
| Unity.TextMeshPro | 1693 | 88 | 5.2% |
| Facepunch.UnityEngine | 902 | 232 | 25.7% |
| UnityEngine.CoreModule | 11531 | 50 | 0.4% |

Ported: Flexbox FlexElementBase / FlexElement / FlexColumnsElement / FlexAspectRatio / FlexText's
IFlexNode half / FlexLayoutManager's queue (unjudged: dead in the server DLL); uGUI LayoutUtility,
LayoutRebuilder, the layout queue of CanvasUpdateRegistry, LayoutGroup, Horizontal / Vertical /
GridLayoutGroup, LayoutElement, ContentSizeFitter, AspectRatioFitter, CanvasScaler, Slider, Scrollbar,
Toggle, ToggleGroup (value, visuals' anchors, event order, Selectable's state, Toggle's graphic fade
and click), ScrollRect (statics; bounds, LateUpdate, wheel, normalized position, scrollbar
coupling / visibility / viewport expand, its layout and canvas-element sides), Selectable
(pointer / select handlers, CanvasGroup interactability, ColorTint through `Graphic.CrossFadeColor`;
SpriteSwap / Animation change nothing), Button (click, submit and its
coroutine), ColorBlock, ColorTween and TweenRunner's coroutine, `Graphic.color`, Image (properties,
layout values, simple / sliced / tiled / filled meshes; no sprite mesh), RawImage's quad, VertexHelper,
Shadow / Outline / PositionAsUV1, `Graphic.DoMeshGeneration`, Graphic's dirty flags, `Rebuild` and
the graphic queue of CanvasUpdateRegistry, RectMask2D + MaskableGraphic clipping and culling run by
the frame, MaskUtilities, `Clipping.FindCullAndClipWorldRect`, Mask and the stencil side of
MaskableGraphic, EventSystem's selection, ExecuteEvents, Selectable's static list and navigation
(`FindSelectable*`, `OnMove`), pointer presses and drags on Slider / Scrollbar (click repeat) /
ScrollRect; LeanTween (pool, update loop, LTDescr setters and eases, easing table; no sequences,
paths, rotation or world-space moves); Flexbox FlexTransition; Rust.UI
RustLayout, RustLayoutOrder, RectTransformEx.SetSize / SetWidth / SetHeight / DoAutoLayout,
RustControl, StyleAsset / StyleColorSet (tweened too), RustButton, RustToggle, RustSlider (value and
drag), RustWrapper,
RustStyler, RustText's auto-size, RustIcon; UIGradient's setters (Coffee.UIEffects); CoreModule's managed RectTransform helpers
(corners, local / world matrices included), Bounds, Vector / Color equality and `Color.Lerp`,
`Mathf.SmoothDamp`.
Ported without a vector: `CanvasScaler.set_referenceResolution` (scenarios set the field), the
`targetDisplay > 0` branch, AspectRatioFitter on a root canvas object, Image's tile-limit branch (the
oracle drops a scenario that logs).

## Prefab census
Regenerate: `cargo run --profile iter -p rsf-uiload --bin uicensus` (reads the player's install; 1389 UI roots = every RectTransform of every bundle section whose parent is none or a plain Transform, plus catalog prefabs with a Canvas on a plain-Transform root; by source: 712 BuildPlayer-AssetScene, 1 BuildPlayer-MenuBackground, 8 BuildPlayer-UI, 6 BuildPlayer-WorkshopEditor, 60 CAB (asset bundle), 602 under a plain Transform).

**74.1% of the script components instantiate** (145199 of 196002 MonoBehaviours over 1389 UI prefabs, 130528 nodes); 99.4% of the native ones (125980 of 126710: Canvas, CanvasGroup, CanvasRenderer). 75 prefabs instantiate whole; 413 carry Flexbox components; 0 failed to read.
Unmodelled in the hierarchy: 143 nodes on a plain Transform, 1443 with a rotation.

| DLL | component instances | instantiated | share | classes | classes ported |
|---|---|---|---|---|---|
| (native) | 126710 | 125980 | 99.4% | 18 | 3 |
| UnityEngine.UI | 103508 | 96168 | 92.9% | 25 | 19 |
| Facepunch.Flexbox | 30688 | 29157 | 95.0% | 5 | 3 |
| Rust.UI | 30080 | 19252 | 64.0% | 34 | 8 |
| Assembly-CSharp | 25353 | 0 | 0.0% | 722 | 0 |
| UIEffect | 2574 | 622 | 24.2% | 4 | 1 |
| com.olegknyazev.softmask | 2053 | 0 | 0.0% | 2 | 0 |
| Unity.TextMeshPro | 821 | 0 | 0.0% | 4 | 0 |
| LeTai.TrueShadow | 612 | 0 | 0.0% | 3 | 0 |
| Assembly-CSharp-firstpass | 185 | 0 | 0.0% | 9 | 0 |
| Rust.Workshop | 44 | 0 | 0.0% | 16 | 0 |
| CurvedTextMeshPro | 36 | 0 | 0.0% | 1 | 0 |
| Wardddev.FlexibleColorPicker | 30 | 0 | 0.0% | 2 | 0 |
| Unity.RenderPipelines.Core.Runtime | 9 | 0 | 0.0% | 1 | 0 |
| Rust.RenderPipeline | 5 | 0 | 0.0% | 1 | 0 |
| Coffee.UIParticle | 2 | 0 | 0.0% | 1 | 0 |
| Rust.Global | 2 | 0 | 0.0% | 2 | 0 |

Top unported classes:

| class | DLL | instances | prefabs |
|---|---|---|---|
| Rust.UI.RustFlexText | Rust.UI | 9078 | 377 |
| UnityEngine.UI.Text | UnityEngine.UI | 6524 | 195 |
| Tooltip | Assembly-CSharp | 4884 | 136 |
| ServerBrowserTag | Assembly-CSharp | 2329 | 13 |
| SoftMasking.SoftMaskable | com.olegknyazev.softmask | 1805 | 131 |
| Coffee.UIEffects.UIShadow | UIEffect | 1769 | 218 |
| DragMe | Assembly-CSharp | 1370 | 63 |
| DropMe | Assembly-CSharp | 1357 | 67 |
| ItemIcon | Assembly-CSharp | 1338 | 61 |
| Facepunch.Flexbox.FlexTransition | Facepunch.Flexbox | 1227 | 264 |
| NonDrawingGraphic | Assembly-CSharp | 931 | 209 |
| MapMarkerIconSelector | Assembly-CSharp | 793 | 12 |

The command prints the rest (every instantiated class, where the object references point).

## TextMeshPro scope
Unity.TextMeshPro has no InternalCall of its own; layout is managed end to end, so it is portable and
judgeable with static atlases. Size (decompiled lines): `GenerateTextMesh` ≈ 1,800, `ValidateHtmlTag`
≈ 1,200 (88 tags, hashed inline), `CalculatePreferredValues` ≈ 600 (a second copy of the layout loop),
`SetArraySizes` ≈ 370, `PopulateTextProcessingArray` ≈ 280; ≈ 8,500 lines for the whole text path.

- Oracle: `tools/uioracle/tmp` builds a second exe, `tmporacle` (`sh tools/uioracle/tmp_run.sh
  <command>`; the real Unity.TextMeshPro.dll cannot share a process with uioracle's shim of the same
  name). Same overlay, own directory `out/uioracle/overlay-tmp/<build>/`; TMP's extra icalls (Material
  property bag, Shader ids, Mesh / CanvasRenderer stores, profiler markers, object names) are
  `native/Icalls.Tmp.cs` + `TmpWorld.cs`. One process runs a whole file: `TmpFonts.ResetStatics` clears
  TMP's static registries per scenario, and reversing a file gives the same vectors.
- Font tables: JSON by serialized field name, floats as bits. `tmporacle synth --seed n` writes a
  synthetic one (tracked: `data/vectors/ui/tmp/fonts/synth-1`, `synth-3`); `cargo run -p rsf-assets
  --bin rsf-assets-tmpfont` exports the client install's 34 TMP_FontAssets, their materials and TMP
  Settings to `out/uioracle/fonts/` (never tracked). Both sides read the same file. `tmp_fonts.py`
  lists the stems usable as a scenario font (static atlas, chain on disk).
- Scenario (`gen --seed --count --level 1..7 --font a,b [--max-words n]`): font stem, text, rect,
  pivot, the component's serialized fields by name (`pre.f`), `TMP_Settings` overrides (line-breaking
  tables, Hangul rule, missing-glyph character), `pref` = extra `GetPreferredValues(w, h)` queries.
  Levels add: 2 whitespace / Unicode / escapes / spacing / wrapping modes / margins, 3 alignment, font
  style and weight, colour, 4 tags, 5 overflow modes and visibility limits, 6 auto-size, 7 uv mapping
  and preferred queries.
- Vector (`post`): counts, every `characterInfo` / `lineInfo` / `wordInfo` / `linkInfo` / `pageInfo`
  record, the glyph and font each character resolved to, each material's vertices (position, uv0,
  uv2, colour), `m_fontSize` / truncation / padding / margins, preferred and rendered values; all as
  8-hex fields in the order `TmpKind.cs` lists (`tests/common/record.rs` mirrors it).
- Check: `sh tools/uioracle/tmp_test.sh [vectors.jsonl]` (tracked file by default; the test prints
  the counts; a scenario whose font table is absent is skipped and counted). A differing scenario:
  `py -3 tools/uioracle/tmp_reduce.py <scenarios> <src>` shrinks it; `tmp_show.py` decodes a vector.
  Mutations: `py -3 tools/uioracle/tmp_mutate.py tools/uioracle/mutations/tmp.tsv <log>
  [RSF_TMP_VECTORS=<soak>]` — mutate.py's format, plus a time limit (some mutants never return) and
  a resumable log. Soak files live in `out/uioracle/tmp/`.
- The DLL itself never returns from some inputs (a negative text width under Ellipsis is one):
  the runner restarts past them and drops the scenario; scenarios that throw or log are dropped too.
- .NET `char` classification (`IsLetterOrDigit`, `IsPunctuation`, `ToUpper`, …) comes from the oracle
  runtime's own tables: `tmporacle chars` → `crates/rsf-tmp/data/chars.bin`.

Not judged (the port either cuts it or carries it unverified):
- `<sprite>`, `<style>` (stripped from the server DLL), `<gradient>` and colour-gradient presets,
  vertex gradient, `<font>` / `<material>` other than `default` (resource lookups), `<rotate>`
  (`Quaternion.Euler` is native; the port's formula is unverified), `<scale>`'s y component.
- Dynamic atlas population (`FontEngine.*`): dynamic fonts are left out of fallback and weight
  chains on both sides. Ligatures, glyph variants, emoji fallback, multi-atlas fonts.
- Right-to-left (branches kept, never run), linked overflow, masking, world-space canvases, a
  canvas scale other than 1, `TMP_SubMeshUI` objects themselves (their meshes are judged as
  `meshInfo[i]`), SDF shaders and the mesh upload, `TMP_InputField`, `SetText` formatting,
  `TextMeshPro` (the 3D component).
- Ported from memory of Unity's reference source, not this build's code (CoreModule is not
  decompiled): `Bounds` size round trip, `Color` → `Color32`, `Matrix4x4.Rotate` (layout_util.rs).

## Next
1. RustText / RustFlexText / FlexText on rsf-tmp's preferred values (`rsf_tmp::preferred`) in place
   of the stand-in: the oracle's TMP shim gives way to the real DLL and every Rust.UI vector is
   regenerated; that also instantiates the census's largest unported class.
2. The loader: FlexTransition and FlexGraphicTransform (unrotated, or against rsf-unity's matrices as
   a model) as components, sprites and textures (metrics from the install) so the `prefab` kind can
   judge meshes, `StyleAsset.Transition.Curve`, prefabs past 400 nodes (221 never run), the 1,389
   roots against the 1,298 Canvases.
3. GraphicRegistry and GraphicRaycaster (what a pointer hits), then an input module on top of
   `execute_events`; RustInput (TMP_InputField), RustOption, RustSlider's number input.
4. The sprite-mesh path of Image; `UnityEngine.UI.Text` (6,524 instances) stays out unless a
   legacy-text port is wanted.
5. Assembly-CSharp's UI scripts by census count (Tooltip, DragMe / DropMe, ItemIcon, …): 0 of 722
   classes; each needs game state behind it.
