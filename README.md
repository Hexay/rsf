<div align="center">

# RSF

**R**ust **S**erver **F**ramework

[![Discord](https://img.shields.io/badge/Discord-Join%20us-5865F2?logo=discord&logoColor=white)](https://discord.gg/TH8zQJWYvD)

[Quick Start](#quick-start) • [Features](#features) • [Documentation](#documentation) • [Contributing](#contributing)

</div>

RSF is a from-scratch server for [Rust](https://rust.facepunch.com/), the game by Facepunch Studios, written in
Rust, the language. It speaks the game's own network protocol, so the normal game client can join it, and it aims to
behave exactly like the official server.

> [!IMPORTANT]
> RSF is under heavy development and not ready for public servers. It targets one game build at a time, currently
> `26139947` (network protocol 2635).

## Goals

- **Parity**: Match the official server's behaviour, down to the bytes it sends.
- **Performance**: A native server built on `bevy_ecs` and `tokio`.
- **Compatibility**: The normal game client, vanilla `.map` and `.sav` files, and Oxide plugins.
- **Security**: Vanilla's server-side checks and AntiHack, enforced.
- **Testability**: Ported code is checked against recordings of the official server.

## Features

Checked items are implemented, but not all of them match vanilla everywhere yet.

- Server
  - [x] Steam and development authentication
  - [x] Map loading and transfer
  - [x] Loading and saving worlds
  - [x] Console, admin commands and WebRCON
  - [x] AntiHack
  - [x] Server occlusion
- Gameplay
  - [x] Gathering, loot and crafting
  - [x] Building, stability and decay
  - [x] Doors, locks, storage and ovens
  - [x] Combat, wounding and respawning
  - [x] Metabolism and medical items
  - [x] Electricity
  - [x] Farming
  - [x] Weather
  - [x] Clans
- World
  - [x] Airdrop, cargo ship, Chinook, patrol helicopter and Bradley
  - [x] Monument puzzles, oil rig crates and the excavator
  - [x] Vehicles and siege weapons (W.I.P.)
  - [x] Animal and NPC AI (W.I.P.)
  - [ ] Christmas events
- Plugins
  - [x] Oxide/uMod plugin host (W.I.P., off by default)
- Clients
  - [x] Headless client for tests and bots, localhost only
  - [x] Graphical client (W.I.P.)

## Quick Start

You need Linux, [Rust](https://rustup.rs/), [Task](https://taskfile.dev/), the .NET SDK and your own copy of the
official dedicated server. RSF ships no game files: it extracts the data it needs from your copy.
[LINUX-INSTALL.md](docs/truth/LINUX-INSTALL.md) explains how to download the right build.

```sh
git clone https://github.com/Hexay/rsf.git
cd rsf
export SERVER_DIR=/path/to/rust-dedicated-server

# Once per game build: extract game data, generate a test world, prepare colliders
task truth
task m2:sav
task bake:all

# Start the server on localhost
task server -- +server.ip 127.0.0.1 +rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav
```

`task server` uses development authentication, which trusts any SteamID, so keep it on localhost. To join with the game
client, see [REAL-CLIENT-JOIN.md](docs/server/REAL-CLIENT-JOIN.md).

## Documentation

- [Server settings and subsystems](docs/server/SERVER.md)
- [Plugins](docs/server/PLUGINS.md)
- [Headless client](docs/client/HEADLESS-CLIENT.md) and [graphical client](crates/rsf-game/README.md)
- [How recorded sessions are replayed and compared](docs/net/REPLAY.md)
- [Project direction](research/00-SYNTHESIS.md)

## Contributing

**[Join us on Discord](https://discord.gg/TH8zQJWYvD)** for questions and bug reports.

Start with the [contributor rules](docs/net/FIX-AGENT-BRIEF.md). Every ported function names the original method it comes from and needs a
check against the official server. Never commit game files or decompiled code.

```sh
task server:test   # server tests
task vectors       # ported functions against recorded calls
```

## Legal

RSF is an independent project, not affiliated with or endorsed by Facepunch Studios. Rust and its assets belong to
Facepunch Studios. This repository has no license yet, so all rights are reserved.
