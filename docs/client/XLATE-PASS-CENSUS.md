# Shader pass census

Generated: `shader-oracle pass-census --runs out/client/gate/state --out <this file>`. Route: how rsf-game draws the
shader's materials (docs/client/MATERIALS-XLATE.md § Switch); `forward` = `route::forward` takes the shader, and
a pass reading a global without a value still keeps the fallback (`xlate-forward`'s `globals.md` has the verdicts). Run columns: camera-visible draws of the shader
over the run's scenes in the client gate's last statediff check, as fallback / DEFERRED / forward (`-`: none drawn). Slots: material slots of the install's
MeshRenderers and SkinnedMeshRenderers (particle, trail and line renderers are not counted); in brackets the static slots on one of
Unity's built-in meshes, and the skinned slots whose renderer is stored with a non-zero blend shape weight.
Materials are counted once per name. Passes: the first sub-shader's, by LightMode, with Unity enum numbers (`[x]` = driven
by material float x).

| route | shaders | materials | static slots | skinned slots |
|---|---|---|---|---|
| fallback | 40 | 382 | 2297 (197) | 278 |
| forward | 118 | 1114 | 18375 (17114) | 8 |
| held | 2 | 7 | 15 | 0 |
| ported | 21 | 7058 | 768984 (2484) | 12105 |
| translated | 36 | 489 | 7988 (297) | 1599 |

run1: 9 draws on the fallback mapping, 31 on a DEFERRED pass, 0 on a forward pass.

run2: 9 draws on the fallback mapping, 31 on a DEFERRED pass, 0 on a forward pass.

run3: 9 draws on the fallback mapping, 31 on a DEFERRED pass, 0 on a forward pass.

run4: 9 draws on the fallback mapping, 31 on a DEFERRED pass, 0 on a forward pass.

| shader | route | materials | static slots | skinned slots | queue | run1 | run2 | run3 | run4 | passes |
|---|---|---|---|---|---|---|---|---|---|---|
| Standard | fallback | 192 | 304 | 197 | 2000 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2) |
| Particles/Refraction | fallback | 29 | 0 | 0 | 3000 | - | - | - | - | GrabPass; ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/FXVille Blood World Lighting | fallback | 20 | 0 | 0 | 3000 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0) |
| UI/Unlit/Transparent | fallback | 17 | 14 (5) | 0 | 2000 | - | - | - | - | - |
| Custom/Standard Glass Refraction Glass AR | fallback | 13 | 59 | 69 | 3000 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Standard Refraction | fallback | 13 | 349 (4) | 1 | 3000 | - | - | - | - | GrabPass; FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Particles/Water Drop | fallback | 12 | 0 | 0 | 3000 | - | - | - | - | GrabPass; Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Shader Forge/BRZone | fallback | 9 | 46 (29) | 0 | 3000 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 0) |
| UI/HDR Font | fallback | 7 | 0 | 0 | 2000 | - | - | - | - | - |
| Nature/Water/Lake | fallback | 6 | 31 (29) | 0 | 2900 | - | - | - | - | WaterForward (Blend 1 10, ZWrite 0, Cull 0); WaterBodyDepthNormals (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/Standard Refraction With Fog | fallback | 5 | 424 (3) | 0 | 3000 | 9 / 0 / 0 | 9 / 0 / 0 | 9 / 0 / 0 | 9 / 0 / 0 | GrabPass; FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| FX/Ghostly | fallback | 5 | 0 | 0 | 3000 | - | - | - | - | GrabPass; FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2) |
| Nature/Water/Moonpool | fallback | 5 | 28 (18) | 0 | 2900 | - | - | - | - | WaterForward (Blend 1 10, ZWrite 0, Cull 0); WaterBodyDepthNormals (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/Simple Water | fallback | 4 | 16 (2) | 0 | 3000 | - | - | - | - | GrabPass; FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Transparent With Detail | fallback | 4 | 53 (3) | 9 | 3000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]) |
| UI/OptimisedBlur | fallback | 4 | 0 | 0 | 3000 | - | - | - | - | GrabPass; ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/Standard Impact Glass | fallback | 3 | 18 | 0 | 3000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]) |
| Legacy Shaders/Transparent/Diffuse | fallback | 3 | 7 | 2 | 3000 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2) |
| Nature/Water/River | fallback | 3 | 3 | 0 | 2900 | - | - | - | - | WaterForward (Blend 1 10, ZWrite 0, Cull 0); WaterBodyDepthNormals (Blend 1 0, ZWrite 1, Cull 0) |
| Particles/Standard Unlit | fallback | 3 | 14 (9) | 0 | 2000 | - | - | - | - | GrabPass; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); ALWAYS (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]) |
| Custom/LiquidBottle | fallback | 2 | 3 | 0 | 3000 | - | - | - | - | GrabPass; FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2) |
| Custom/NeonSign | fallback | 2 | 38 | 0 | 3000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite 0, Cull [_Cull]); FORWARDADD (Blend 5 1, ZWrite 0, Cull [_Cull]) |
| Custom/Standard Refraction With Fog (Underwater Labs) | fallback | 2 | 406 (4) | 0 | 3000 | - | - | - | - | GrabPass; FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Glass/GlassTransparent | fallback | 2 | 2 | 0 | 3000 | - | - | - | - | GrabPass; FORWARDBASE (Blend 5 10, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 1, Cull 2) |
| Particles/Tinted Refraction | fallback | 2 | 0 | 0 | 3000 | - | - | - | - | GrabPass; ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/Mirror Simple Water | fallback | 1 | 0 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2) |
| Custom/WaterWindow | fallback | 1 | 2 | 0 | 2901 | - | - | - | - | GrabPass; ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Custom/Wire | fallback | 1 | 4 | 0 | 3000 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Effects/Binocular Effect | fallback | 1 | 0 | 0 | 3000 | - | - | - | - | GrabPass; ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Effects/Explosions/Distortion/CullBack | fallback | 1 | 9 | 0 | 3000 | - | - | - | - | GrabPass; ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Effects/Explosions/Distortion/ParticlesCutOut | fallback | 1 | 0 | 0 | 3000 | - | - | - | - | GrabPass; ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| FX/Pixelate | fallback | 1 | 50 (50) | 0 | 3000 | - | - | - | - | GrabPass; ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| FX/Pixelate-RRP | fallback | 1 | 0 | 0 | 3000 | - | - | - | - | RustForwardRefractive (Blend 1 0, ZWrite 0, Cull 2) |
| Nature/Floating Ice Sheets | fallback | 1 | 331 | 0 | 2470 | - | - | - | - | SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]); FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]) |
| Nature/Water/Ocean | fallback | 1 | 26 (26) | 0 | 2900 | - | - | - | - | FORWARDBASE (Blend 1 10, ZWrite 1, Cull 0); None (Blend 1 0, ZWrite 1, Cull 0); None (Blend 1 0, ZWrite 0, Cull 0) |
| Particles/Rain | fallback | 1 | 0 | 0 | 3050 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 0); FORWARDADD (Blend 5 1, ZWrite 0, Cull 0) |
| TextMeshPro/Distance Field (Surface) | fallback | 1 | 12 | 0 | 3000 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull [_CullMode]); FORWARDADD (Blend 5 1, ZWrite 0, Cull [_CullMode]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Time of Day/Clear Depth | fallback | 1 | 29 | 0 | 1000 | - | - | - | - | SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| UI/Default Font | fallback | 1 | 0 | 0 | 2000 | - | - | - | - | - |
| Water/DepthMask | fallback | 1 | 19 (15) | 0 | 2460 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); WaterDepthMask (Blend 1 0, ZWrite 1, Cull 0) |
| Particles/Additive (HDR) | forward | 213 | 150 (114) | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Particles/VertexLit Blended Custom | forward | 201 | 24 (18) | 8 | 3000 | - | - | - | - | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Decal/Deferred Decal | forward | 171 | 8 (8) | 0 | 2000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull [_DecalCull]); ALWAYS (Blend 1 0, ZWrite 0, Cull [_DecalCull]); ALWAYS (Blend 5 1, ZWrite 0, Cull [_DecalCull]) |
| TextMeshPro/Distance Field | forward | 44 | 27 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 0, Cull [_CullMode]) |
| Effects/Explosions/Particles/Alpha Blended | forward | 35 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Rust/Flare | forward | 35 | 10424 (10424) | 0 | 3000 | - | - | - | - | Vertex (Blend 1 1, ZWrite 0, Cull 0) |
| Particles/Pixel Lit 6-Point | forward | 26 | 0 | 0 | 3000 | - | - | - | - | Vertex (Blend 5 10, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Particles/Additive | forward | 22 | 5 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| FX/Additive Billboard | forward | 21 | 6503 (6503) | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Particles/Pixel Add Advanced | forward | 21 | 0 | 0 | 3000 | - | - | - | - | Vertex (Blend 5 1, ZWrite 0, Cull 0) |
| Particles/Alpha Blended | forward | 19 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull [_Cull]) |
| Particles/Beam | forward | 18 | 8 (8) | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Time of Day/Cloud Billboard Far | forward | 16 | 750 | 0 | 2520 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Particles/Pixel Lit Advanced | forward | 15 | 0 | 0 | 3000 | - | - | - | - | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Effects/Explosions/Particles/InterpolatedAlphaBlended | forward | 13 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Additive (Soft) | forward | 13 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 6, ZWrite 0, Cull 0) |
| UI/Background Blur | forward | 13 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/VertexLit Blended | forward | 12 | 1 (1) | 0 | 3000 | - | - | - | - | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/FCP_Gradient | forward | 10 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Developer/Debug Highlight | forward | 10 | 0 | 0 | 3100 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2); ALWAYS (Blend 5 10, ZWrite 1, Cull 2); RustLit (Blend 5 10, ZWrite 1, Cull 2) |
| Legacy Shaders/Particles/Alpha Blended | forward | 8 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Pixel Lit Blended Custom | forward | 8 | 0 | 0 | 3000 | - | - | - | - | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Projector/Caustics Scroll | forward | 6 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Rust/AnimalTrail | forward | 6 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| TextMeshPro/Distance Field - Depth Offset | forward | 6 | 98 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 0, Cull [_CullMode]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_CullMode]) |
| Unlit/ColorOnly | forward | 6 | 21 (7) | 0 | 4000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Map | forward | 5 | 1 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Sprites/UltimateBillboard | forward | 5 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| UI/Background Blur Spread | forward | 5 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/screenImageShader | forward | 5 | 79 | 0 | 2998 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 1, Cull 0) |
| Particles/Lit Smoke Emissive Flame | forward | 4 | 0 | 0 | 3000 | - | - | - | - | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Rust/Flare_Orb | forward | 4 | 28 (28) | 0 | 3000 | - | - | - | - | Vertex (Blend 5 1, ZWrite 0, Cull 0) |
| Unlit/screenInterferenceShader | forward | 4 | 0 | 0 | 2998 | - | - | - | - | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| Legacy Shaders/Transparent/Cutout/VertexLit | forward | 3 | 0 | 0 | 2450 | - | - | - | - | Vertex (Blend 1 0, ZWrite 1, Cull 2); VertexLM (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Particles/VertexLit Additive | forward | 3 | 0 | 0 | 3000 | - | - | - | - | Vertex (Blend 5 1, ZWrite 0, Cull 0) |
| UI-Pixelate | forward | 3 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| UI/AlphaMask | forward | 3 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Unlit/Transparent-Scroll | forward | 3 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Unlit/Transparent-TimeScaled | forward | 3 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/Color | forward | 3 | 1 (1) | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/FoliageDisplace | forward | 2 | 1 (1) | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Effects/Blood | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| FX/ReentrySheath | forward | 2 | 2 | 0 | 3010 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Hidden/DebugLine | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Legacy Shaders/Particles/Additive | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Legacy Shaders/Particles/Alpha Blended Premultiply | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| Mobile/Particles/Alpha Blended | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Alpha Blended Premultiply | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| Sprites/Multiply | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 0 3, ZWrite 0, Cull 0) |
| UI/AdditiveNoZTest | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| UI/BlurredSprite | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/CompassStrip | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/FoilShader | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/SkinViewer/GlowBackground | forward | 2 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Unlit/TVStatic | forward | 2 | 1 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/FoliageDisplaceRefresh | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| Custom/ServerMap | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/Simple Emissive | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Custom/Skin Viewer Backdrop | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Effects/Binocular Effect (RRP) | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Effects/BloodNoSmooth | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| Effects/Scope Effect | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| FX/Construction Wireframe | forward | 1 | 0 | 0 | 4000 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| FX/DartBoardReticule | forward | 1 | 2 (1) | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 1, Cull 2) |
| FX/Distance Flare | forward | 1 | 0 | 0 | 2999 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| FX/GlowBlend | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Material Overlays/Darkness Clamp | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Material Overlays/Linear Fog | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Particles/Aurora | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Rust/CloudDisplay | forward | 1 | 30 | 0 | 2530 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 1, Cull 2) |
| Rust/Foreground Fog | forward | 1 | 30 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Rust/SatelliteBillboard | forward | 1 | 0 | 0 | 1020 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Rust/TerrainHole | forward | 1 | 0 | 0 | 1899 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 1); ALWAYS (Blend 1 0, ZWrite 0, Cull 2); ALWAYS (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/TerrainHoleMap | forward | 1 | 0 | 0 | 1899 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Rust/TerrainHoleStencil | forward | 1 | 0 | 0 | 1899 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 1); ALWAYS (Blend 1 0, ZWrite 0, Cull 2); ALWAYS (Blend 1 0, ZWrite 1, Cull 0) |
| Skybox/Procedural | forward | 1 | 0 | 0 | 1000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Sprites/Default | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| TextMeshPro/Distance Field NoZTest | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 10, ZWrite 0, Cull [_CullMode]) |
| Time of Day/Atmosphere | forward | 1 | 30 | 0 | 1050 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Time of Day/Clear Alpha | forward | 1 | 1 | 0 | 2510 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| Time of Day/Cloud Billboard Near | forward | 1 | 0 | 0 | 2540 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Time of Day/Cloud Layer | forward | 1 | 30 | 0 | 2530 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Time of Day/Moon | forward | 1 | 30 | 0 | 1040 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| Time of Day/Skybox | forward | 1 | 0 | 0 | 1000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Time of Day/Space | forward | 1 | 30 | 0 | 1010 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| Time of Day/Stars | forward | 1 | 30 | 0 | 1020 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Time of Day/Sun | forward | 1 | 30 | 0 | 1030 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| UI/Additive | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| UI/AlphaClear | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| UI/AlphaClearNoZTest | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| UI/Colourize | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Default | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Default NoAlpha | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| UI/Edge Fade | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Flashlight Reveal | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Fog Of War | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/ItemIcon | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/MaskClear | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 0 1, ZWrite 0, Cull 0) |
| UI/NoZTest | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/PlayerPreviewRemoveSegments | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Reticle | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend [_BlendA] [_BlendB], ZWrite 0, Cull 0) |
| UI/SkinViewer/VerticalGradientGlow | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| UI/StencilMask | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/StencilMaskedScreen | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Threshold Color | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Vignette | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/ArcadeRTDraw | forward | 1 | 0 | 0 | 2998 | - | - | - | - | ALWAYS (Blend 1 1, ZWrite 1, Cull 0) |
| Unlit/Colored Transparent | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Unlit/Draw Glow | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/FlashShader | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 1, Cull 2) |
| Unlit/GL Opaque | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/GL Transparent | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Unlit/PlayerPreviewGlowShader | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/Screen Image UI | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/Texture | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/Transparent | forward | 1 | 0 | 0 | 3000 | - | - | - | - | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Unlit/VertexNormalDebugger | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/devNoZ | forward | 1 | 0 | 0 | 2000 | - | - | - | - | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/CarvablePumpkin | held | 5 | 11 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); FORWARDBASE (Blend 1 0, ZWrite 1, Cull [_Cull]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Custom/CarvablePumpkinLOD | held | 2 | 4 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard | ported | 3901 | 375052 (2316) | 7093 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard (Specular setup) | ported | 977 | 50213 (125) | 2448 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Blend 4-Way | ported | 521 | 83600 (7) | 207 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Terrain Blend (Specular setup) | ported | 375 | 35646 (7) | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Blend Layer | ported | 289 | 27909 (4) | 79 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Core/Foliage Billboard | ported | 216 | 4494 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Cloth (Specular setup) | ported | 213 | 1671 (4) | 1163 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Core/Foliage | ported | 190 | 154036 | 105 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDBASE (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_FaceCulling]); UsePass Hidden/RustRenderPipeline/MotionVectors/WINDMOTIONVECTORS; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_FaceCulling]) |
| Rust/Standard Cloth | ported | 123 | 1706 | 637 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Decal | ported | 123 | 12568 (21) | 57 | 2000 | - | - | - | - | SHADOWCASTER (Blend 1 0, ZWrite 0, Cull 0) |
| Rust/Standard Decal (Specular setup) | ported | 28 | 14838 | 16 | 2000 | - | - | - | - | SHADOWCASTER (Blend 1 0, ZWrite 0, Cull 0) |
| Rust/Standard Blend 4-Way (Specular setup) | ported | 24 | 2257 | 21 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard + Wind | ported | 21 | 4302 | 34 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); UsePass Hidden/RustRenderPipeline/MotionVectors/WINDMOTIONVECTORS; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard + Specular Glare | ported | 16 | 92 | 150 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); RustForwardOpaque (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard + Wind (Specular setup) | ported | 14 | 246 | 50 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); UsePass Hidden/RustRenderPipeline/MotionVectors/WINDMOTIONVECTORS; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Blend Layer (Specular setup) | ported | 14 | 334 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Decal (Poster) | ported | 4 | 5 | 0 | 2000 | - | - | - | - | SHADOWCASTER (Blend 1 0, ZWrite 0, Cull 0) |
| Rust/Standard Livestock | ported | 4 | 10 | 45 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Particle | ported | 2 | 0 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Wire | ported | 2 | 0 | 0 | 3000 | - | - | - | - | FORWARDBASE (Blend 5 10, ZWrite 0, Cull [_Cull]); FORWARDADD (Blend 5 1, ZWrite 0, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Snow Area | ported | 1 | 5 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Developer/LocalCoord Diffuse (Specular Setup) | translated | 110 | 166 (166) | 0 | 2450 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Autodesk Interactive | translated | 100 | 227 | 1 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull 2); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Core/Skin | translated | 41 | 0 | 1113 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 0); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/Standard Packed Mask Blend | translated | 37 | 1502 | 110 | 2000 | 0 / 31 / 0 | 0 / 31 / 0 | 0 / 31 / 0 | 0 / 31 / 0 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Developer/LocalCoord Diffuse (Metallic Setup) | translated | 18 | 18 (18) | 0 | 2450 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Developer/WorldCoord Diffuse | translated | 17 | 249 (113) | 0 | 2450 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/Standard Terrain | translated | 17 | 437 | 0 | 2100 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); None (Blend 1 0, ZWrite 1, Cull 2) |
| Core/Generic (deprecated) | translated | 16 | 169 | 5 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDBASE (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_FaceCulling]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_FaceCulling]) |
| Custom/StandardWithDecal | translated | 14 | 338 | 25 | 2450 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Core/Fur | translated | 13 | 26 | 38 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); UsePass Hidden/RustRenderPipeline/MotionVectors/FURMOTIONVECTORS; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Core/Hair | translated | 13 | 17 | 181 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 0); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); UsePass Hidden/RustRenderPipeline/MotionVectors/WINDMOTIONVECTORS; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/Deferred Normals | translated | 13 | 13 | 121 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/CritterMovement | translated | 12 | 51 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/StandardWithTwoDecal | translated | 11 | 273 | 0 | 2450 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/EnvironmentFishCritter | translated | 6 | 7 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 1, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/CarvablePumpkinInterior | translated | 5 | 9 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Custom/Lightbulb | translated | 5 | 674 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Foliage | translated | 5 | 30 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Nature/Cliff | translated | 4 | 129 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Cliff_LOD | translated | 4 | 43 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Ice Sculpture | translated | 3 | 1 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite 1, Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Nature/Cliff_Basic | translated | 3 | 3489 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2) |
| Particles/Standard Surface | translated | 3 | 0 | 0 | 2000 | - | - | - | - | GrabPass; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); DEFERRED (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]) |
| Core/Liquid | translated | 2 | 26 | 2 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); UsePass Hidden/RustRenderPipeline/MotionVectors/WINDMOTIONVECTORS; SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/DiscoFloorShader | translated | 2 | 17 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/PaintballPellets | translated | 2 | 15 | 3 | 2450 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/StandardMap | translated | 2 | 3 | 0 | 2450 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/Stone Sculpture | translated | 2 | 9 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite 1, Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| FX/MirrorReflection | translated | 2 | 39 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/CritterJellyfish | translated | 1 | 4 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/XMasLight | translated | 1 | 2 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/ice_sculpture | translated | 1 | 0 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull [_CullMode]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_CullMode]) |
| Legacy Shaders/Transparent/Cutout/Diffuse | translated | 1 | 0 | 0 | 2450 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Mobile/Diffuse | translated | 1 | 0 | 0 | 2000 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Cliff_Basic_Snow | translated | 1 | 5 | 0 | 2000 | - | - | - | - | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Terrain/Diffuse | translated | 1 | 0 | 0 | 1901 | - | - | - | - | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
