# Experiment: server-shipped managed DLLs as a C# source for the client

2026-12-12. Question: does the dedicated-server install ship real, unobfuscated managed code for the
client's UI stack and other client-relevant libraries, so agents can port from C# instead of Ghidra?

**Answer: yes for every library DLL (UI stack, text, SRP, Facepunch libs); no for Assembly-CSharp's
client logic, which is removed (not stubbed) and stays Ghidra-only. Serialized field layouts survive
everywhere.**

## Inputs and method

- Server: `C:/rust-builds/289-26139947/RustDedicated_Data/Managed` (256 DLLs). `C:/steamcmd` holds
  build 25902425 (older); `C:/rust-builds/public-27148878` was re-checked for § 1 only.
- Client: `out/il2cpp/26140533/` inspector `methodDefinitions.tsv`, `ghidra-in/cpp/appdata/il2cpp-types.h`,
  `GameAssembly.dll` (raw call scan). The Ghidra server was not running and was not started: every
  client-side number is table-only.
- Body scan (Cecil), per method: `nobody` (abstract/extern/icall), stub = `empty` (ret only) + `throw`
  (≤3 instrs ending in throw) + `default` (≤5 instrs, constants + ret), `trivctor`, `real` (the rest).
- Scripts and raw tables, untracked: `out/exp-managed-ui/` (`mscan/`, `dlls-<build>.tsv`, `*.py`).
- Decompile: pinned `ilspycmd 9.0.0.7889 -p`, rsre layout, 37 assemblies, 0 failures →
  `out/decomp/26139947-managed-ui/src/<assembly>/` (22 MB, ~4,200 files, ~381k lines; no `index.json`).

## 1. Per-DLL body fractions (build 26139947)

No server DLL has one hashed (`%<40 hex>`) or non-ASCII type/method/field name: **nothing is
obfuscated server-side**. real% = (real + trivctor) / methods with a body. "C# lines" = decompiled.

| DLL | KB | types | methods | no body | stub | real | real% | C# lines |
|---|---|---|---|---|---|---|---|---|
| Rust.UI | 425 | 110 | 612 | 1 | 15 | 538 | 97.5 | 16.4k |
| Rust.UI.Toolkit | 129 | 129 | 795 | 0 | 0 | 727 | 100 | 8.1k |
| Facepunch.Flexbox | 54 | 37 | 205 | 24 | 13 | 162 | 92.8 | 2.8k |
| Unity.TextMeshPro | 423 | 179 | 1,710 | 17 | 77 | 1,575 | 95.5 | 31.0k |
| UnityEngine.UI | 288 | 212 | 2,002 | 96 | 103 | 1,755 | 94.6 | 22.8k |
| UIEffect | 53 | 36 | 257 | 3 | 8 | 236 | 96.9 | 3.0k |
| LeTai.TrueShadow | 85 | 63 | 407 | 27 | 10 | 357 | 97.4 | 4.7k |
| Coffee.UIParticle | 65 | 45 | 284 | 1 | 21 | 249 | 92.6 | 3.4k |
| com.olegknyazev.softmask | 46 | 34 | 207 | 7 | 3 | 187 | 98.5 | 2.2k |
| RTLTMPro | 37 | 26 | 108 | 0 | 1 | 106 | 99 | 2.1k |
| Rust.RenderPipeline | 238 | 221 | 839 | 3 | 24 | 741 | 97.1 | 13.4k |
| Unity.RenderPipelines.Core.Runtime | 1,184 | 768 | 5,394 | 458 | 172 | 4,566 | 96.5 | 67.0k |
| Unity.RenderPipelines.GPUDriven.Runtime | 247 | 243 | 985 | 56 | 20 | 885 | 97.8 | 15.8k |
| Assembly-CSharp-firstpass | 1,411 | 2,387 | 9,952 | 2,200 | 206 | 7,437 | 97.3 | 86.2k |
| Assembly-CSharp | 10,269 | 7,682 | 45,668 | 777 | 1,909 | 39,846 | 95.7 (§ 3) | (rsre) |
| Rust.Data | 2,002 | 535 | 12,039 | 9 | 259 | 11,761 | 97.8 | (rsre) |
| Rust.Global | 126 | 114 | 585 | 33 | 9 | 519 | 98.4 | (rsre) |
| Rust.Workshop | 674 | 88 | 1,085 | 0 | 51 | 1,002 | 95.3 | 14.0k |
| Facepunch.System / .Unity / .UnityEngine | 99 / 128 / 144 | 90 / 144 / 79 | 619 / 711 / 918 | 21 / 3 / 16 | 26 / 12 / 16 | 557 / 635 / 860 | 95.7 / 98.3 / 98.2 | (rsre) |
| Unity.Cinemachine | 481 | 407 | 2,153 | 121 | 86 | 1,870 | 95.8 | 34.6k |

- Small DLLs, all 93.5–100% real: Rust.FileSystem, Rust.World, Rust.Localization, Rust.Demo, Rust.Platform*,
  Rust.Clans*, Facepunch.Sqlite / .Input / .Skeleton / .BurstCloth, NewAssembly (8–201 methods each).
- The 3–7% stubs are the natural baseline (empty virtuals, `NotSupported` throwers): Unity's own
  `UnityEngine.UI` sits at 5.4%, same as the Facepunch DLLs. **No library DLL is stripped to stubs.**
- Build 27148878: same picture (Rust.UI 626 methods / 551 real, Flexbox 206 / 164, TMP 1,709 / 1,575,
  UnityEngine.UI 2,002 / 1,756, Assembly-CSharp 47,304 / 41,360; 0 hashed names).
- Managed and complete: uGUI layout groups, `LayoutRebuilder`, `CanvasScaler`, `Graphic`/`Image` mesh
  generation, masks, `EventSystem`/raycasters, `ScrollRect`, all TMP layout, TextCore
  (`UnityEngine.TextCoreTextEngineModule` 956 real of 1,030), UIElements (13,805 real of 16,207).
- Not there: Unity's native side. `RectTransform`, `Canvas`, `CanvasRenderer` (`UnityEngine.UIModule`:
  102 of 241 methods bodiless), `TextGenerator`, `Animator` are icall shells.

## 2. Assembly-CSharp: client code is removed, field layouts stay

The server Assembly-CSharp is 95.7% real bodies, but that is server/shared code. Client-only methods
are **deleted from the type**, not stubbed, so the stub detector cannot see them:

- Of 5,014 top-level classes/structs, 1,729 have no method besides constructors; 1,236 of those still
  carry instance fields; 1,052 are types whose client twin has >3 methods.
- UI-named types (`UI*`, `*Panel`, `*Icon`, `*HUD`, `*Tooltip`, `*Menu`, `*Screen`, `*Dialog`,
  `*ViewModel`…): 433 types, 340 method-less shells, 419 methods in total (377 real), yet 2,800
  instance fields, 2,684 of them Unity-serialized. Only 23 of the 433 have ≥5 real methods.
- Over the 4,331 types named on both sides, the client lists 179,811 methods against the server's
  23,607, and only 1,598 server methods (7%) keep a plain name on the client.

61 client-facing classes (`classes.py`). sM/real = server non-ctor methods / with real body; F/ser =
instance fields / serialized; cM = client method rows; fM = server field names found in the client
`__Fields` struct.

| class | sM | real | F/ser | cM | fM | verdict |
|---|---|---|---|---|---|---|
| PlayerWalkMovement / BaseMovement | 0 / 0 | 0 | 2/2, 0/0 | 275 / 328 | 2 / 0 | shells |
| PlayerInput / InputState | 1 / 11 | 1 / 11 | 2/1, 3/2 | 264 / 12 | – | shell / whole |
| PlayerEyes | 30 | 30 | 4/2 | 448 | 2 | shared math only |
| PlayerModel | 13 | 12 | 108/102 | 1,866 | 102 | fields only |
| ViewModel / BaseViewModel | 0 / 2 | 0 / 0 | 1/1, 18/18 | 106 / 461 | 1 / 18 | shells |
| ViewmodelBob / Sway / Lower / Punch | 0 / 0 / 1 / 0 | 0 | 5/5, 5/5, 4/4, 4/4 | 23 / 19 / 14 / 12 | all | shells, tuning fields intact |
| IronSights / IronsightAimPoint | 0 / 2 | 0 / 2 | 12/12, 1/1 | 62 / 9 | all | shells |
| HeldEntity | 54 | 40 | 26/21 | 557 | 21 | server half only |
| AttackEntity / BaseMelee | 24 / 24 | 15 / 19 | 23/22, 23/23 | 170 / 200 | all ser | server half only |
| BaseProjectile | 89 | 86 | 66/48 | 555 | 48 | server half only |
| Projectile | 6 | 5 | 51/35 | 298 | 35 | fields; flight sim client-only |
| RecoilProperties / HitTest | 1 / 6 | 1 / 5 | 22/22, 22/22 | 7 / – | 22 / – | data whole |
| Planner / Construction | 30 / 14 | 30 / 14 | 3/1, 46/36 | 313 / 110 | all ser | server placement; ghost client-only |
| SkinnedMultiMesh / Wearable | 1 / 8 | 1 / 4 | 18/12, 42/41 | 220 / 127 | 11 / 41 | fields only |
| Ragdoll | 25 | 23 | 21/18 | 236 | 18 | server ragdoll only |
| LaserBeam / AnimationEvents / MeshLOD / RendererLOD / FoliageGrid | 0 / 1 / 1 / 3 / 1 | 0 / 1 / 1 / 1 / 0 | 12/12, 9/9, 1/1, 5/5, 5/5 | 60 / 105 / 151 / 323 / 451 | all ser | shells |
| Effect / EffectLibrary / EffectRecycle | 4 / 0 / 0 | 4 / 0 / 0 | 9/9, 0/0, 5/5 | – / – / 53 | – | data whole; library emptied |
| SoundDefinition / SoundManager / Sound | 5 / 0 / 3 | 3 / 0 / 3 | 30/30, 1/1, 7/7 | 41 / 130 / 577 | 29 / 1 / 7 | shells, definition fields whole |
| MusicManager / AmbienceManager | 4 / 2 | 2 / 2 | 26/26, 11/10 | 219 / 170 | all ser | shells |
| ItemIcon | 3 | 0 (3 stubs) | 39/36 | 320 | 36 | shell |
| LootPanel / UIInventory / UIHUD / UIChat | 0 | 0 | 5/5, 8/8, 15/15, 22/22 | 87 / 70 / 58 / 213 | all | shells |
| MapInterface / MapView | 0 / 1 | 0 / 0 | 34/34, 58/58 | 185 / 498 | all | shells |
| ItemDefinition | 51 | 51 | 70/51 | 473 | 51 | whole (shared) |
| MainCamera / LocalPlayer | 14 / 0 | 14 / 0 | 0/0 | 293 / – | – | statics only / emptied |
| WaterSystem | 43 | 40 | 12/10 | 521 | 10 | server queries only |
| BaseEntity / BasePlayer | 430 / 844 | 384 / 833 | 47/8, 206/8 | 3,220 / 4,187 | 7 / 3 | server side whole |
| VirtualScroll (A-CS) | 16 | 16 | 10/7 | 85 | 7 | whole |
| RustButton / RustText / RustControl (Rust.UI) | 34 / 22 / 15 | 33 / 22 / 14 | 20/18, 16/9, 9/7 | 226 / 133 / 126 | 18 / 9 / 7 | whole |
| FlexElementBase / FlexElement (Flexbox) | 34 / 14 | 29 / 14 | 18/13, 6/5 | 242 / 100 | 13 / 5 | whole |

`ConstructionGuide` and `MuzzleFlash` do not exist under those names. Totals: 59 of 61 exist; 28 have
≤2 methods (shells); 24 have ≥5 real methods, all server/shared or library classes; 894 serialized
instance fields present. **Fields are the usable part:** every checked shell keeps its full
serialized field list with real names and types in declaration order (the typetree order of prefab
data). The client struct has private fields the server lacks (ItemIcon 52 vs 39, PlayerWalkMovement
49 vs 2), so the server class gives the *serialized* layout, not client memory offsets.

## 3. Name dictionary (server names ↔ client hashes)

What the client obfuscator does, measured from the tables (the decoy reading is inferred from counts
and native sizes; not confirmed by decompiling):

- Hashed methods lose their metadata signature: 264,719 of 269,037 hashed Assembly-CSharp methods read
  `Void %hash()`, and 206,717 are listed without `this`. **Signature / param-count matching is out.**
- Method counts are inflated 4–10x in obfuscated assemblies, 1.1x in unobfuscated ones: Rust.UI 5.9x,
  Flexbox 6.6x, UIEffect 9.9x, TrueShadow 7.8x, Assembly-CSharp 7.6x, FlexibleColorPicker 78x (a
  third-party picker with no client-only code) vs UnityEngine.UI / TMP / SRP Core 1.1x. `RustButton`:
  34 server methods, 226 client rows, 200 hashed, eight 4.3–4.9 KB bodies where the server has one
  `ApplyStyle`; vtables carry extra slots; order is shuffled. Most hashed rows in a class are decoys,
  and they are not separable by call edges (136 of the 200 have one).
- Not obfuscated on the client at all: Unity.TextMeshPro, UnityEngine.UI, softmask, SRP Core,
  Facepunch.Nexus/Ping, Rust.FileSystem (97–100% of server method names verbatim).
- Fields: serialized names kept; private fields hashed and reference types erased to `Object*`; no
  decoy fields (RustButton 20 = 20, same order).
- The hash is a deterministic function of the member name across the game (not plain SHA-1 of the
  name; salt unknown): `OnRpcMessage` is one hash across 305 types (Jaccard 1.0), static non-virtual
  `__GetWeaverID` one hash across 45 types (0.98). One learned pair names that member everywhere.

| method | scope | result |
|---|---|---|
| A. plain name kept on client, same type name | Rust.UI | 202 / 421 server methods (48%) |
| | Facepunch.Flexbox | 43 / 150 (29%) |
| | Assembly-CSharp | 1,598 / 23,607 (7%); type names 5,624 / 8,855 plain |
| B. type-set correlation: hash declared in the same set of types as a server name | names in ≥4 common types, all dumped assemblies | 645 candidates: 143 at Jaccard ≥0.99, 219 at ≥0.8 (strict 1:1 set equality: 32) |
| C. call-graph anchoring: raw `E8/E9` scan → named direct callees/callers, containment score, unique best | Rust.UI + Flexbox | self-test on plain methods: 23 / 245 decided (9%), 23 / 23 correct; hashed: 39 / 326 resolved (12%) |
| D. field layout | the 61 classes | serialized fields by name; private fields by position only where counts agree |

Three classes:

- **Rust.UI.RustButton**: type plain; fields 20/20 (18 by name, 2 private by position); methods 25/34
  by plain name (74%). The other 9 (3 property pairs, `ApplyStyle`, 2 local functions) sit among 200
  hashed rows; B and C resolved none.
- **PlayerWalkMovement**: type plain; serialized fields 2/2; methods 0/270: the server has no method
  to offer a name. Client plain names are Unity messages only (`OnCollisionStay`, `OnDestroy`…).
- **ItemIcon**: type plain; serialized fields 36/36; methods 3/3 by plain name, all 3 empty stubs
  server-side; 311 hashed client rows unnamed.

Overall: for Rust.UI + Flexbox, A + C name 284 / 571 server methods (50%) from tables alone, and it
hardly matters there because the C# is complete. For Assembly-CSharp client logic the dictionary is
not the bottleneck: the server has no body to pair with. B yields a few hundred cross-type names
(RPC / sync-var / override plumbing) worth loading as Ghidra labels.

## 4. Conclusion

Portable from real C# now (`out/decomp/26139947-managed-ui/src/`, which also holds the UnityEngine
UIModule / TextRendering / TextCore modules, Facepunch.Ping/Nexus, EZSoftBone and FlexibleColorPicker):

- **UI foundation**: uGUI layout and widgets (`LayoutGroup` family, `ContentSizeFitter`,
  `LayoutRebuilder`, `CanvasScaler`, `Graphic`/`Image`/`Mask`, `ScrollRect`, `Selectable`, event system),
  Rust.UI controls (`RustButton`, `RustText`, `RustControl`, style sets…), Facepunch.Flexbox, softmask,
  UIEffect, TrueShadow, UIParticle, RTLTMPro, Rust.UI.Toolkit.
- **Text**: all of TextMeshPro (layout, rich text, font-asset tables) + TextCore font/text engines.
- **Render pipeline managed side**: Rust.RenderPipeline, SRP Core, GPUDriven.Runtime (volume framework,
  render-graph plumbing, feature settings; shaders stay DXBC work).
- **Libraries**: Rust.Workshop/Localization/FileSystem/Demo/Platform*/Global/Data, the Facepunch.* libs,
  firstpass, Cinemachine.
- **Every Assembly-CSharp component's serialized field layout**, plus shared data classes (`ItemDefinition`,
  `RecoilProperties`, `Effect`, `HitTest`, `InputState`, `Construction`) and shared math (`PlayerEyes`).

Ghidra-only (unchanged): Assembly-CSharp client behaviour: movement (`PlayerWalkMovement`), viewmodel
bob/sway/lower/punch, `IronSights`, client halves of `HeldEntity`/`BaseProjectile`/`BaseMelee`/`Planner`,
`Projectile` flight, `PlayerModel`, `SkinnedMultiMesh`, sound, effects, LODs, foliage, water rendering,
and every game panel's logic (`ItemIcon`, `LootPanel`, `MapInterface`, `UIInventory`, `UIHUD`, `UIChat`).
Native Unity (`RectTransform`, `Canvas` batching, `TextGenerator`, `Animator`) is in neither source.

Corrects scope-inventory § 4 risk 1: uGUI layout, TMP and Flexbox are managed, not native Unity code.

Next steps (efforts are estimates):

1. **Index the DLLs** (~0.5 day). Give `rsre snapshot` a client assembly list so `task rsre -- xref|show`
   and `/// port:` tags resolve against them. Keep it out of `assemblies.json`: adding them there
   changes the server ledger's coverage denominator (rsre README § Port ledger).
2. **Serialized-layout export** (~0.5–1 day). Cecil → per-component serialized field list for
   `rsf-assets`, covering the 1,236 shell components instead of hand-written or Ghidra-derived layouts.
3. **Label import** (~1 day, optional). Feed A + B pairs into the il2cpp `labels` stage. First confirm
   the decoy reading by decompiling two same-size `RustButton` clones.
4. **Port order**: uGUI layout + Flexbox + Rust.UI controls (42k lines of C# in total, layout itself a
   few thousand), then TMP layout (31k lines, the largest single item), as vector-checkable ports.
5. Per new build: rerun the decompile and the scanner; 27148878 shows no change in stripping policy.
