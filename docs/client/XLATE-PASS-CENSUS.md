# Shader pass census

Generated: `shader-oracle pass-census --out <this file>`. Route: how rsf-game draws the
shader's materials (docs/client/MATERIALS-XLATE.md § Switch). Slots: material slots of the install's
MeshRenderers and SkinnedMeshRenderers (particle, trail and line renderers are not counted).
Materials are counted once per name. Passes: the first sub-shader's, by LightMode, with Unity enum numbers (`[x]` = driven
by material float x).

| route | shaders | materials | static slots | skinned slots |
|---|---|---|---|---|
| fallback | 158 | 1496 | 20672 | 286 |
| held | 2 | 7 | 15 | 0 |
| ported | 21 | 7058 | 768984 | 12105 |
| translated | 36 | 489 | 7988 | 1599 |

| shader | route | materials | static slots | skinned slots | queue | passes |
|---|---|---|---|---|---|---|
| Particles/Additive (HDR) | fallback | 213 | 150 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Particles/VertexLit Blended Custom | fallback | 201 | 24 | 8 | 3000 | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Standard | fallback | 192 | 304 | 197 | 2000 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2) |
| Decal/Deferred Decal | fallback | 171 | 8 | 0 | 2000 | ALWAYS (Blend 5 10, ZWrite 0, Cull [_DecalCull]); ALWAYS (Blend 1 0, ZWrite 0, Cull [_DecalCull]); ALWAYS (Blend 5 1, ZWrite 0, Cull [_DecalCull]) |
| TextMeshPro/Distance Field | fallback | 44 | 27 | 0 | 3000 | ALWAYS (Blend 1 10, ZWrite 0, Cull [_CullMode]) |
| Effects/Explosions/Particles/Alpha Blended | fallback | 35 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Rust/Flare | fallback | 35 | 10424 | 0 | 3000 | Vertex (Blend 1 1, ZWrite 0, Cull 0) |
| Particles/Refraction | fallback | 29 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Pixel Lit 6-Point | fallback | 26 | 0 | 0 | 3000 | Vertex (Blend 5 10, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Particles/Additive | fallback | 22 | 5 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| FX/Additive Billboard | fallback | 21 | 6503 | 0 | 3000 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Particles/Pixel Add Advanced | fallback | 21 | 0 | 0 | 3000 | Vertex (Blend 5 1, ZWrite 0, Cull 0) |
| Particles/FXVille Blood World Lighting | fallback | 20 | 0 | 0 | 3000 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0) |
| Particles/Alpha Blended | fallback | 19 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull [_Cull]) |
| Particles/Beam | fallback | 18 | 8 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| UI/Unlit/Transparent | fallback | 17 | 14 | 0 | 2000 | - |
| Time of Day/Cloud Billboard Far | fallback | 16 | 750 | 0 | 2520 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Particles/Pixel Lit Advanced | fallback | 15 | 0 | 0 | 3000 | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/Standard Glass Refraction Glass AR | fallback | 13 | 59 | 69 | 3000 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Standard Refraction | fallback | 13 | 349 | 1 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Effects/Explosions/Particles/InterpolatedAlphaBlended | fallback | 13 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Additive (Soft) | fallback | 13 | 0 | 0 | 3000 | ALWAYS (Blend 1 6, ZWrite 0, Cull 0) |
| UI/Background Blur | fallback | 13 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/VertexLit Blended | fallback | 12 | 1 | 0 | 3000 | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Water Drop | fallback | 12 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/FCP_Gradient | fallback | 10 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Developer/Debug Highlight | fallback | 10 | 0 | 0 | 3100 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2); ALWAYS (Blend 5 10, ZWrite 1, Cull 2); RustLit (Blend 5 10, ZWrite 1, Cull 2) |
| Shader Forge/BRZone | fallback | 9 | 46 | 0 | 3000 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 0) |
| Legacy Shaders/Particles/Alpha Blended | fallback | 8 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Pixel Lit Blended Custom | fallback | 8 | 0 | 0 | 3000 | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| UI/HDR Font | fallback | 7 | 0 | 0 | 2000 | - |
| Nature/Water/Lake | fallback | 6 | 31 | 0 | 2900 | WaterForward (Blend 1 10, ZWrite 0, Cull 0); WaterBodyDepthNormals (Blend 1 0, ZWrite 1, Cull 0) |
| Projector/Caustics Scroll | fallback | 6 | 0 | 0 | 3000 | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Rust/AnimalTrail | fallback | 6 | 0 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| TextMeshPro/Distance Field - Depth Offset | fallback | 6 | 98 | 0 | 3000 | ALWAYS (Blend 1 10, ZWrite 0, Cull [_CullMode]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_CullMode]) |
| Unlit/ColorOnly | fallback | 6 | 21 | 0 | 4000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Map | fallback | 5 | 1 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/Standard Refraction With Fog | fallback | 5 | 424 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| FX/Ghostly | fallback | 5 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2) |
| Nature/Water/Moonpool | fallback | 5 | 28 | 0 | 2900 | WaterForward (Blend 1 10, ZWrite 0, Cull 0); WaterBodyDepthNormals (Blend 1 0, ZWrite 1, Cull 0) |
| Sprites/UltimateBillboard | fallback | 5 | 0 | 0 | 3000 | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| UI/Background Blur Spread | fallback | 5 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/screenImageShader | fallback | 5 | 79 | 0 | 2998 | ALWAYS (Blend 1 1, ZWrite 1, Cull 0) |
| Custom/Simple Water | fallback | 4 | 16 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Transparent With Detail | fallback | 4 | 53 | 9 | 3000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]) |
| Particles/Lit Smoke Emissive Flame | fallback | 4 | 0 | 0 | 3000 | Vertex (Blend 5 10, ZWrite 0, Cull 0) |
| Rust/Flare_Orb | fallback | 4 | 28 | 0 | 3000 | Vertex (Blend 5 1, ZWrite 0, Cull 0) |
| UI/OptimisedBlur | fallback | 4 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/screenInterferenceShader | fallback | 4 | 0 | 0 | 2998 | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| Custom/Standard Impact Glass | fallback | 3 | 18 | 0 | 3000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]) |
| Legacy Shaders/Transparent/Cutout/VertexLit | fallback | 3 | 0 | 0 | 2450 | Vertex (Blend 1 0, ZWrite 1, Cull 2); VertexLM (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Legacy Shaders/Transparent/Diffuse | fallback | 3 | 7 | 2 | 3000 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2) |
| Nature/Water/River | fallback | 3 | 3 | 0 | 2900 | WaterForward (Blend 1 10, ZWrite 0, Cull 0); WaterBodyDepthNormals (Blend 1 0, ZWrite 1, Cull 0) |
| Particles/Standard Unlit | fallback | 3 | 14 | 0 | 2000 | GRABPASS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); ALWAYS (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]) |
| Particles/VertexLit Additive | fallback | 3 | 0 | 0 | 3000 | Vertex (Blend 5 1, ZWrite 0, Cull 0) |
| UI-Pixelate | fallback | 3 | 0 | 0 | 3000 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| UI/AlphaMask | fallback | 3 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Unlit/Transparent-Scroll | fallback | 3 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Unlit/Transparent-TimeScaled | fallback | 3 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/Color | fallback | 3 | 1 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/FoliageDisplace | fallback | 2 | 1 | 0 | 2000 | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Custom/LiquidBottle | fallback | 2 | 3 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2) |
| Custom/NeonSign | fallback | 2 | 38 | 0 | 3000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite 0, Cull [_Cull]); FORWARDADD (Blend 5 1, ZWrite 0, Cull [_Cull]) |
| Custom/Standard Refraction With Fog (Underwater Labs) | fallback | 2 | 406 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Effects/Blood | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| FX/ReentrySheath | fallback | 2 | 2 | 0 | 3010 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Glass/GlassTransparent | fallback | 2 | 2 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); FORWARDBASE (Blend 5 10, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 1, Cull 2) |
| Hidden/DebugLine | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Legacy Shaders/Particles/Additive | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Legacy Shaders/Particles/Alpha Blended Premultiply | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| Mobile/Particles/Alpha Blended | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Particles/Alpha Blended Premultiply | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| Particles/Tinted Refraction | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Sprites/Multiply | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 0 3, ZWrite 0, Cull 0) |
| UI/AdditiveNoZTest | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| UI/BlurredSprite | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/CompassStrip | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/FoilShader | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/SkinViewer/GlowBackground | fallback | 2 | 0 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Unlit/TVStatic | fallback | 2 | 1 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/FoliageDisplaceRefresh | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| Custom/Mirror Simple Water | fallback | 1 | 0 | 0 | 2000 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2) |
| Custom/ServerMap | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Custom/Simple Emissive | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Custom/Skin Viewer Backdrop | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Custom/WaterWindow | fallback | 1 | 2 | 0 | 2901 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Custom/Wire | fallback | 1 | 4 | 0 | 3000 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 2); FORWARDADD (Blend 5 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Effects/Binocular Effect | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Effects/Binocular Effect (RRP) | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Effects/BloodNoSmooth | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 2 0, ZWrite 0, Cull 0) |
| Effects/Explosions/Distortion/CullBack | fallback | 1 | 9 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Effects/Explosions/Distortion/ParticlesCutOut | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Effects/Scope Effect | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| FX/Construction Wireframe | fallback | 1 | 0 | 0 | 4000 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| FX/DartBoardReticule | fallback | 1 | 2 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 1, Cull 2) |
| FX/Distance Flare | fallback | 1 | 0 | 0 | 2999 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| FX/GlowBlend | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| FX/Pixelate | fallback | 1 | 50 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0); ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| FX/Pixelate-RRP | fallback | 1 | 0 | 0 | 3000 | RustForwardRefractive (Blend 1 0, ZWrite 0, Cull 2) |
| Material Overlays/Darkness Clamp | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Material Overlays/Linear Fog | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Nature/Floating Ice Sheets | fallback | 1 | 331 | 0 | 2470 | SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]); FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]) |
| Nature/Water/Ocean | fallback | 1 | 26 | 0 | 2900 | FORWARDBASE (Blend 1 10, ZWrite 1, Cull 0); None (Blend 1 0, ZWrite 1, Cull 0); None (Blend 1 0, ZWrite 0, Cull 0) |
| Particles/Aurora | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Particles/Rain | fallback | 1 | 0 | 0 | 3050 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull 0); FORWARDADD (Blend 5 1, ZWrite 0, Cull 0) |
| Rust/CloudDisplay | fallback | 1 | 30 | 0 | 2530 | ALWAYS (Blend 1 10, ZWrite 1, Cull 2) |
| Rust/Foreground Fog | fallback | 1 | 30 | 0 | 2000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Rust/SatelliteBillboard | fallback | 1 | 0 | 0 | 1020 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| Rust/TerrainHole | fallback | 1 | 0 | 0 | 1899 | ALWAYS (Blend 1 0, ZWrite 0, Cull 1); ALWAYS (Blend 1 0, ZWrite 0, Cull 2); ALWAYS (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/TerrainHoleMap | fallback | 1 | 0 | 0 | 1899 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| Rust/TerrainHoleStencil | fallback | 1 | 0 | 0 | 1899 | ALWAYS (Blend 1 0, ZWrite 0, Cull 1); ALWAYS (Blend 1 0, ZWrite 0, Cull 2); ALWAYS (Blend 1 0, ZWrite 1, Cull 0) |
| Skybox/Procedural | fallback | 1 | 0 | 0 | 1000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Sprites/Default | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 10, ZWrite 0, Cull 0) |
| TextMeshPro/Distance Field (Surface) | fallback | 1 | 12 | 0 | 3000 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull [_CullMode]); FORWARDADD (Blend 5 1, ZWrite 0, Cull [_CullMode]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| TextMeshPro/Distance Field NoZTest | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 10, ZWrite 0, Cull [_CullMode]) |
| Time of Day/Atmosphere | fallback | 1 | 30 | 0 | 1050 | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Time of Day/Clear Alpha | fallback | 1 | 1 | 0 | 2510 | ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| Time of Day/Clear Depth | fallback | 1 | 29 | 0 | 1000 | SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Time of Day/Cloud Billboard Near | fallback | 1 | 0 | 0 | 2540 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Time of Day/Cloud Layer | fallback | 1 | 30 | 0 | 2530 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Time of Day/Moon | fallback | 1 | 30 | 0 | 1040 | ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| Time of Day/Skybox | fallback | 1 | 0 | 0 | 1000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| Time of Day/Space | fallback | 1 | 30 | 0 | 1010 | ALWAYS (Blend 1 0, ZWrite 0, Cull 2) |
| Time of Day/Stars | fallback | 1 | 30 | 0 | 1020 | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| Time of Day/Sun | fallback | 1 | 30 | 0 | 1030 | ALWAYS (Blend 1 1, ZWrite 0, Cull 2) |
| UI/Additive | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 1, ZWrite 0, Cull 0) |
| UI/AlphaClear | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| UI/AlphaClearNoZTest | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| UI/Colourize | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Default | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Default Font | fallback | 1 | 0 | 0 | 2000 | - |
| UI/Default NoAlpha | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 1 0, ZWrite 0, Cull 0) |
| UI/Edge Fade | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Flashlight Reveal | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Fog Of War | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/ItemIcon | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/MaskClear | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 0 1, ZWrite 0, Cull 0) |
| UI/NoZTest | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/PlayerPreviewRemoveSegments | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Reticle | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend [_BlendA] [_BlendB], ZWrite 0, Cull 0) |
| UI/SkinViewer/VerticalGradientGlow | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 1, ZWrite 0, Cull 0) |
| UI/StencilMask | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/StencilMaskedScreen | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Threshold Color | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| UI/Vignette | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/ArcadeRTDraw | fallback | 1 | 0 | 0 | 2998 | ALWAYS (Blend 1 1, ZWrite 1, Cull 0) |
| Unlit/Colored Transparent | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Unlit/Draw Glow | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/FlashShader | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 5 10, ZWrite 1, Cull 2) |
| Unlit/GL Opaque | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/GL Transparent | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Unlit/PlayerPreviewGlowShader | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/Screen Image UI | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 0) |
| Unlit/Texture | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/Transparent | fallback | 1 | 0 | 0 | 3000 | ALWAYS (Blend 5 10, ZWrite 0, Cull 2) |
| Unlit/VertexNormalDebugger | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Unlit/devNoZ | fallback | 1 | 0 | 0 | 2000 | ALWAYS (Blend 1 0, ZWrite 1, Cull 2) |
| Water/DepthMask | fallback | 1 | 19 | 0 | 2460 | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); WaterDepthMask (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/CarvablePumpkin | held | 5 | 11 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); FORWARDBASE (Blend 1 0, ZWrite 1, Cull [_Cull]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Custom/CarvablePumpkinLOD | held | 2 | 4 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard | ported | 3901 | 375052 | 7093 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard (Specular setup) | ported | 977 | 50213 | 2448 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Blend 4-Way | ported | 521 | 83600 | 207 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Terrain Blend (Specular setup) | ported | 375 | 35646 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Blend Layer | ported | 289 | 27909 | 79 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Core/Foliage Billboard | ported | 216 | 4494 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Cloth (Specular setup) | ported | 213 | 1671 | 1163 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Core/Foliage | ported | 190 | 154036 | 105 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDBASE (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_FaceCulling]); ALWAYS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_FaceCulling]) |
| Rust/Standard Cloth | ported | 123 | 1706 | 637 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Decal | ported | 123 | 12568 | 57 | 2000 | SHADOWCASTER (Blend 1 0, ZWrite 0, Cull 0) |
| Rust/Standard Decal (Specular setup) | ported | 28 | 14838 | 16 | 2000 | SHADOWCASTER (Blend 1 0, ZWrite 0, Cull 0) |
| Rust/Standard Blend 4-Way (Specular setup) | ported | 24 | 2257 | 21 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard + Wind | ported | 21 | 4302 | 34 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); ALWAYS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard + Specular Glare | ported | 16 | 92 | 150 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); RustForwardOpaque (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard + Wind (Specular setup) | ported | 14 | 246 | 50 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); ALWAYS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Blend Layer (Specular setup) | ported | 14 | 334 | 0 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Decal (Poster) | ported | 4 | 5 | 0 | 2000 | SHADOWCASTER (Blend 1 0, ZWrite 0, Cull 0) |
| Rust/Standard Livestock | ported | 4 | 10 | 45 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Particle | ported | 2 | 0 | 0 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Wire | ported | 2 | 0 | 0 | 3000 | FORWARDBASE (Blend 5 10, ZWrite 0, Cull [_Cull]); FORWARDADD (Blend 5 1, ZWrite 0, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Rust/Standard Snow Area | ported | 1 | 5 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Developer/LocalCoord Diffuse (Specular Setup) | translated | 110 | 166 | 0 | 2450 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Autodesk Interactive | translated | 100 | 227 | 1 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull 2); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Core/Skin | translated | 41 | 0 | 1113 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 0); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/Standard Packed Mask Blend | translated | 37 | 1502 | 110 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Developer/LocalCoord Diffuse (Metallic Setup) | translated | 18 | 18 | 0 | 2450 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Developer/WorldCoord Diffuse | translated | 17 | 249 | 0 | 2450 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/Standard Terrain | translated | 17 | 437 | 0 | 2100 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); None (Blend 1 0, ZWrite 1, Cull 2) |
| Core/Generic (deprecated) | translated | 16 | 169 | 5 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDBASE (Blend 1 0, ZWrite 1, Cull [_FaceCulling]); FORWARDADD (Blend 1 1, ZWrite 0, Cull [_FaceCulling]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_FaceCulling]) |
| Custom/StandardWithDecal | translated | 14 | 338 | 25 | 2450 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Core/Fur | translated | 13 | 26 | 38 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); ALWAYS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Core/Hair | translated | 13 | 17 | 181 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 0); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); ALWAYS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Rust/Deferred Normals | translated | 13 | 13 | 121 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/CritterMovement | translated | 12 | 51 | 0 | 2000 | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/StandardWithTwoDecal | translated | 11 | 273 | 0 | 2450 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/EnvironmentFishCritter | translated | 6 | 7 | 0 | 2000 | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 1, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/CarvablePumpkinInterior | translated | 5 | 9 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Custom/Lightbulb | translated | 5 | 674 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Foliage | translated | 5 | 30 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Nature/Cliff | translated | 4 | 129 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Cliff_LOD | translated | 4 | 43 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/Ice Sculpture | translated | 3 | 1 | 0 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite 1, Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| Nature/Cliff_Basic | translated | 3 | 3489 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2) |
| Particles/Standard Surface | translated | 3 | 0 | 0 | 2000 | GRABPASS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]); DEFERRED (Blend [_SrcBlend] [_DstBlend], ZWrite [_ZWrite], Cull [_Cull]) |
| Core/Liquid | translated | 2 | 26 | 2 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); ALWAYS (Blend 1 0, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/DiscoFloorShader | translated | 2 | 17 | 0 | 2000 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/PaintballPellets | translated | 2 | 15 | 3 | 2450 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/StandardMap | translated | 2 | 3 | 0 | 2450 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 0); FORWARDADD (Blend 1 1, ZWrite 0, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/Stone Sculpture | translated | 2 | 9 | 0 | 2000 | FORWARDBASE (Blend [_SrcBlend] [_DstBlend], ZWrite 1, Cull [_Cull]); FORWARDADD (Blend [_SrcBlend] 1, ZWrite 0, Cull [_Cull]); DEFERRED (Blend 1 0, ZWrite 1, Cull [_Cull]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_Cull]) |
| FX/MirrorReflection | translated | 2 | 39 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2); FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/CritterJellyfish | translated | 1 | 4 | 0 | 2000 | FORWARDBASE (Blend 1 0, ZWrite 0, Cull 0); FORWARDADD (Blend 1 1, ZWrite 1, Cull 0); DEFERRED (Blend 1 0, ZWrite 1, Cull 0); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 0) |
| Custom/XMasLight | translated | 1 | 2 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Custom/ice_sculpture | translated | 1 | 0 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull [_CullMode]); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull [_CullMode]) |
| Legacy Shaders/Transparent/Cutout/Diffuse | translated | 1 | 0 | 0 | 2450 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Mobile/Diffuse | translated | 1 | 0 | 0 | 2000 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Cliff_Basic_Snow | translated | 1 | 5 | 0 | 2000 | DEFERRED (Blend 1 0, ZWrite 1, Cull 2) |
| Nature/Terrain/Diffuse | translated | 1 | 0 | 0 | 1901 | FORWARDBASE (Blend 1 0, ZWrite 1, Cull 2); FORWARDADD (Blend 1 1, ZWrite 0, Cull 2); DEFERRED (Blend 1 0, ZWrite 1, Cull 2); SHADOWCASTER (Blend 1 0, ZWrite 1, Cull 2) |
