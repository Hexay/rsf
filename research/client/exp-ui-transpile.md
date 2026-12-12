# Experiment: unattended C# → Rust port judged by the original DLL (Facepunch.Flexbox)

2026-12-12, branch wip/client-animation. Question: can a fleet port the managed UI stack (Flexbox,
Rust.UI, TextMeshPro, UnityEngine.UI layout) with no human capture, each port judged by the
install's own DLL? Follows exp-managed-ui.md (the DLLs ship real, unobfuscated bodies).

**Answer: yes.** Flexbox in one sitting, then UnityEngine.UI layout, CanvasScaler and Rust.UI's
RustLayout the same day, each bit-exact on the first or second replay. The method, the oracle, the
vector format, the hazards and the current coverage live in **docs/client/UI-PORT.md**; this file
keeps what was measured once.

## Vectors
See docs/client/UI-PORT.md § Vectors.

## Measurement (Flexbox, the first family)
Wall clock of one agent session (one model, no human input), from `date +%s`:

| step | minutes |
|---|---|
| read repo docs + the 2.8k-line decompile, write uioracle (shim, refs, gen, run), first oracle output | 8.9 |
| translate (6 source files + test harness) to first compile | 5.7 |
| first replay → bit-exact on 200 scenarios (2 replays) | 0.4 |
| soaks, vanilla hang diagnosed, watchdog + restart, ratchet set, cover, mutations, clippy, file split | ~12 |
| total | ~27 |

Iterations to bit-exact: **2 replays**. Replay 1: 163 of 200 scenarios differ, all one class (IL
`neg`, UI-PORT.md § Hazards). Replay 2: 0. Model tokens: not measured. The timer covers one small,
dictionary-free, text-free library: a floor, not a rate for TMP.
Later families (uGUI layout, CanvasScaler, RustLayout), not timed: 0 differ on the first replay each,
one compile error in total; the `neg` sites were read from IL before translating.

Gate strength then, 8 hand mutations of the Flexbox port (reassociation, mul-before-div ×2,
distribution, Clamp → max/min, `neg` → `0 - x`, epsilon → 0, `a/2 - b/2` → `(a-b)/2`): ratchet kills
5, soak 6; the other 2 are equivalent mutants (÷2 is exact; epsilon is one denormal).

## Fractions (`uioracle refs`, methods with a body, direct references)

pure = BCL + value math only; transform = hierarchy / RectTransform / component lookup; glue = any
other engine type. "reach" = glue through same-assembly callees.

| DLL | methods | pure | transform | glue | glue (reach) | top glue types |
|---|---|---|---|---|---|---|
| Facepunch.Flexbox | 181 | 63.0% | 22.7% | 14.4% | 28.2% | TMP_Text, Graphic, VertexHelper, LeanTween |
| Rust.UI | 611 | 47.5% | 13.6% | 39.0% | 61.2% | Graphic, UnityEvent, TMP_Text, CanvasGroup, VideoPlayer |
| Unity.TextMeshPro | 1,693 | 67.3% | 8.4% | 24.3% | 41.3% | Graphic, Material, FontEngine, Mesh, CanvasRenderer |
| UnityEngine.UI | 1,906 | 69.4% | 10.5% | 20.1% | 43.7% | Canvas, UnityEvent, CanvasRenderer, TextGenerator, Sprite |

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
- Verdict: **it does not beat direct LLM translation** here. Worth building instead, from IL:
  (1) a per-method hazard list (`neg`, `conv.i4`, `stackalloc`, statics, dictionary enumeration) for
  the translator; (2) an expression-shape lint: normalise the float expressions of the C# and the
  port and diff them (catches reordering without a vector). A draft may pay as scaffolding for
  3k-line methods (TMP `GenerateTextMesh`); untested.

## Extrapolation (not yet done)

- **UnityEngine.UI**: Slider / Scrollbar / ScrollRect value math, Image / Text mesh generation into
  VertexHelper (sprite rect, border, pivot, pixelsPerUnit as scenario data).
- **TMP layout**: rich-text parsing, line breaking, `GenerateTextMesh`, preferred values, all managed.
  Input = a font asset's tables (glyph, face info, kerning) fed by the field-by-name loader from
  rsf-assets output; static SDF atlases are data. It replaces the text stand-in.
- **Rust.UI**: style application and controls write to Graphic / TMP / CanvasGroup properties: the
  oracle output is the stand-in's property-write trace, not rects. VirtualScroll: rects.

Native behaviour with no oracle from DLLs: Canvas (sorting, batching: ours to design, judged by
pixels via the fidelity harness), CanvasRenderer (a sink), TextGenerator (legacy UI.Text: 21
referencing methods in UnityEngine.UI, 9 in Rust.UI), FontEngine / FreeType rasterising for dynamic
atlases (102 TMP member refs), Sprite packing, Material / shader state, Input and raycast cameras,
VideoPlayer. Client-only `Assembly-CSharp` panels stay Ghidra work (exp-managed-ui.md § 2).
