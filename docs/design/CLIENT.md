# Graphical client — design

End goal: a full graphical client that looks and plays like the Unity client and runs faster.
Asset audit and gap list: `research/12-client-assets.md`.

## Decisions (2026-10-18)

| Topic | Decision |
|---|---|
| Assets | Read at runtime from the player's own Rust install (client bundles, app 252490). Nothing of Facepunch's is shipped, cached into the repo, or baked into distributables. |
| Engine | Bevy app (window, input, audio, assets, scheduling, ECS) with **our own render pipelines** on Bevy's wgpu layer. Stock `bevy_pbr` only for bring-up; replaced pass by pass (terrain → props → foliage/sky/water) and dropped once unused. |
| Fidelity | Shaders hand-written in WGSL from the bundles' shader metadata (properties, keywords, pass state) and the decompiled render-pipeline C#; bundles carry D3D11 bytecode only. Each pass verified by screenshot diff and frame-time capture against vanilla. |
| Reader | `crates/rsf-assets`, forked from `rustmap-assets`: memory-mapped, no temp extraction. |
| Client C# | The server install's library DLLs (UI stack, TMP, SRP) are real code: `rsre snapshot` indexes them, `xref --client` searches them, `rsre layouts` exports every script's serialized fields — see `tools/rsre/README.md` § Client assemblies, § layouts. |
| Crates | `rsf-client` stays a headless library (bots, tests, load) with no Bevy/wgpu dependency. The graphical client is a new Bevy app crate wrapping it as a plugin. Bevy pinned to the version matching the server's `bevy_ecs`. |

## Milestone G1 — walk a live server's world (done 2026-10-19)

Verified by autopilot runs against rsf-server (0 AntiHack corrections) and a manual join. Join
commands: `crates/rsf-game/README.md` § Join a server.

Done when the graphical client joins our server or a local vanilla server through `rsf-client`,
renders terrain from the `.map`, spawns props for world entities as they stream in, and moves a
first-person/free camera driven by the player's networked position. Stock `bevy_pbr` is fine.

## Order

1. `rsf-assets`: fork, alignment fix, mmap reader, scan tool.
2. Fast typed reads for hot classes (Mesh, Texture2D, Material, GameObject/Transform).
3. Meshes → Bevy (incl. tangents, vertex colours, UV2).
4. Textures → GPU, crunch transcoded to BC blocks.
5. Materials → bring-up `StandardMaterial` mapping.
6. Prefab spawning + Rust's LOD components; entity stream → prefab instances.
7. Terrain from `.map` layers.
8. G1. Then WGSL replacement passes (Standard, Terrain first), skinning, animation, audio, particles.
