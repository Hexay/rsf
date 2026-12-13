# rsf-uiload

Reads the UI prefabs of the player's Rust install into the engine-free UI ports (`rsf-ugui`, `rsf-flexbox`,
`rsf-leantween`, `rsf-tmp`) and hands a renderer what to draw. No engine types, no asset data in the repo.
Method, oracle and coverage: `docs/client/UI-PORT.md`.

## Flow

1. `read::Loader::load(path, at)` → `model::Prefab`: nodes, components (`Port` says which crate runs each),
   sprite / texture metric tables with a `assets::Handle` per entry.
2. `instantiate::instantiate(&prefab, screen)` → `Instance { ui, scaler, canvas }`;
   `instantiate::instantiate_flex` / `instantiate_transitions` → the Flexbox tree (same node ids).
3. Run frames (`ui.frame()`; the canvas scaler as `replay::layout` does it).
4. `draw::draw_list(&instance.ui, &prefab)` → `Vec<Draw>`.

## Draw list

One `Draw` per CanvasRenderer that holds a mesh and is not culled, after the frames the caller ran:

| field | meaning |
|---|---|
| `node`, `component` | the graphic, as indices into the prefab's nodes and the node's `Ui` components |
| `canvas`, `sort_order` | the nearest Canvas, and the sorting order of the nearest one with `overrideSorting` (else the root's) |
| `local_to_world` | `Transform.localToWorldMatrix`, column-major; `mesh` positions are local to the node |
| `mesh` | what `Graphic.UpdateGeometry` handed `CanvasRenderer.SetMesh`: positions, colours, uv0-3, normals, tangents, indices |
| `color` | `CanvasRenderer.GetColor()`; multiplies the vertex colours |
| `texture` | `White`, `Texture(i)` or `Sprite(i)` into `Prefab::handles` (a packed sprite's handle names its atlas) |
| `material` | the graphic's own or a stencil copy (`Mask`): id, operation, compare, masks, colour mask |
| `clip` | the RectMask2D rect and softness the renderer was handed, canvas space |

Order: by `sort_order`, then hierarchy order (depth first), which is the order a canvas draws its graphics in.

Judged: the list's node, texture, clip and mesh against the install's DLLs on every prefab with an Image
(`Prefab.Graphics`, `sh tools/uioracle/prefab.sh 0 all`), and that two runs give the same list.

Ours, not judged (native in Unity): the ordering by `sort_order`, `local_to_world`, and the inherited
CanvasGroup alpha, which the list does not carry.

Not in the list yet: text (TextMeshPro meshes come from `rsf-tmp`; nothing joins them here), and
`UIGradient`'s vertex colours (its `ModifyMesh` is not ported: a graphic under one keeps its plain colours).

## Text

`text::TmpMeasure` puts `rsf-tmp` behind both ports' text measures (`rsf_ugui::TextMeasure` for RustText,
`rsf_flexbox::TextMeasure` for FlexText / RustFlexText) and carries TextMeshPro's rect-change handling.
`instantiate` does not build one yet: prefab replays use the oracle's stand-in formula (`TextShim`).

## Tools

- `uicensus [--scripts <dll> [n]]`: what the install's UI prefabs hold and which of it instantiates.
- `uiprefab export <file> [--count n] [--only path]`: prefabs as uioracle scenarios (install data: keep under `out/`).
