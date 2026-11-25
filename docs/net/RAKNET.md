# rsf-raknet: sans-IO RakNet for Facepunch's RakNet.dll

`crates/rsf-raknet` — forked from `acacia-raknet @ cbebe75` (the user's Bedrock RakNet). Design
basis: report 10, the 2026-10-17 transport survey (git history); this file records what the interop tests against the real
`RakNet.dll` established (2026-10-17, staging-25675327).

## Layout

| Path | Responsibility |
|---|---|
| `src/profile.rs` | `Profile::{RUST, BEDROCK}`: every flavour difference, nothing else |
| `src/wire/format.rs` | `Format { byte_order, datagram_timestamps }`: the two build switches that change every packet |
| `src/wire/{offline,connected,datagram}.rs` | encoders/parsers; `golden.rs` byte-exact Rust packets, `roundtrip.rs` both orders |
| `src/reliability/` | send queue (+ `send/loss.rs` ACK/NACK/RTO), receive/reassembly, congestion window |
| `src/conn/`, `src/client/`, `src/server/` | sans-IO state machines (unchanged design from acacia) |
| `src/driver/` | tokio driver: `ServerHandle::bind`, `ClientHandle::connect` |
| `tests/driver.rs` | driver over real loopback sockets |
| `tests/interop/` | `#[ignore]`d FFI interop against `RakNet.dll` (`ffi.rs` wraps the C exports) |

## The Rust profile

| Field | Rust | Bedrock | Evidence |
|---|---|---|---|
| `format.byte_order` | Little | Big | native Reply1 MTU `7805`, ACK count `0100`, frame bit length `9000` |
| `format.datagram_timestamps` | true | false | native data datagrams `84 <u32> <u24 seq>`, ACKs `c0 <u32 echo> ...` |
| `protocol_version` | 6 | 11 | native OCR1 byte 17; native accepts ours |
| `mtu_sizes` | 1400, 1200, 576 | 1492, 1200, 576 | native client OCR1 lengths 1372×4, 1172×4, 548 |
| `internal_addresses` | 10 | 20 | native ConnectionRequestAccepted is 96 B |
| `cookies` | false | true | native Reply1 `hasSecurity=0`, 28 B |
| `pong_length_prefix` | false | true | native pong is 33 B: id, time, guid, magic, nothing else |
| `client_congestion_window` | true | false | stock RakNet always windows; acacia mimics the bursting Bedrock client |
| `server_recv_limits` | 8192 parts, 8 MiB | 512 parts, 2 MiB | Rust server drops messages > 4 MiB (`Server.cs:158`) |

## Facepunch's wire, as observed

Facepunch built RakNet 4.x with `__BITSTREAM_NATIVE_END` (every BitStream integer is
little-endian on x86-64) and `INCLUDE_TIMESTAMP_WITH_DATAGRAMS=1`. Fixed regardless of build:
u24 indices LE, IPv4 address bytes inverted, ports big-endian.

```
data      84 | time u32 LE (µs, wrapping) | seq u24 LE | frames
frame     flags (rel<<5 | split 0x10) | bit length u16 LE | [rel idx u24] [seq idx u24]
          [order idx u24, channel u8] [split count u32 LE, id u16 LE, index u32 LE] | body
ACK       c0 | echoed time u32 LE | count u16 LE | (single u8, min u24 [, max u24])*
NACK      a0 | count u16 LE | records            (no timestamp)
OCR1      05 magic 06 zero-pad to MTU-28
Reply1    06 magic guid u64 LE | 00 | mtu u16 LE
OCR2      07 magic server-addr | mtu u16 LE | guid u64 LE
Reply2    08 magic guid | client-addr | mtu u16 LE | 00
ConnReq   09 guid u64 LE | time u64 LE (ms) | 00
Accepted  10 client-addr | index u16 | 10 × addr | request time | time   (all u64 LE)
NewIncom  13 server-addr | 10 × addr | ping time | pong time
Ping/Pong 00 time u64 LE / 03 ping time, pong time
```

An ACK echoes the newest acknowledged datagram's time; the native side computes RTT from it.
Native fills the first internal-address slots with the host's interface IPs and the rest with
`04 ffffffff 0000` (0.0.0.0:0); we write all ten as 0.0.0.0:0. Native data datagrams always
carry flags `0x84` (needs B and AS, never packet-pair/continuous); ACKs never set B/AS.

Gotcha that cost a debugging round: a stock-layout peer and this build half-interoperate — the
native side ACKs our datagrams but drops every frame (it reads a BE bit length as ~4.6 KB), so
the handshake silently stalls at ConnectionRequest.

## Reused vs changed from acacia-raknet

Reused unchanged in design: sans-IO `Client`/`Server`/`Conn`, reliability (split/reassembly,
ordering, dedup, limits), congestion window, ACK tick, server schedule, cookies, all acacia tests.
Changed: `Profile` + `Format` threaded through the wire layer (byte order, timestamps, address
count, pong prefix, MTUs, cookies, limits); public send API takes `(reliability, channel,
priority)` with channel validation (< 32) and `Priority::Immediate` (jumps the normal queue,
still windowed); `Client::server_guid()`; ACK decoder skips the B/AS float; no `expect`/`unwrap`
in library code; tokio driver added. Stripped: Bedrock MOTD wording, `0xfe` batch docs, the
example. Bedrock behaviour is byte-identical under `Profile::BEDROCK` (acacia tests still pass).

## Tests

- `cargo test -p rsf-raknet`: 57 unit (incl. 8 golden Rust-profile packets, captured native
  datagrams decoded, native handshake replay) + 1 driver test.
- `RSF_RAKNET_DLL=<...>\RakNet.dll cargo test -p rsf-raknet --test interop -- --ignored --nocapture`:
  8 scenarios, all passing; without the variable every test panics with the path hint.

| Scenario | Result |
|---|---|
| native server ↔ our client: 4 modes × 50 msgs (unreliable, reliable, ordered ch 0, ordered ch 3) + 2.5 MiB split, both ways | all delivered, order kept, ~1.2 s; native close → our `ServerClosed` |
| our server ↔ native client: same traffic | all delivered, 0.26–1.25 s; native close → our `ClientClosed`; native pins our GUID |
| loss 10% + reversed bursts, both directions (our server ↔ native client) | every reliable message once, ordered in order, 2.5 MiB intact both ways (34–40 s); we resent 1.3–1.4k datagrams, sent ~40 NACKs; 44–46/50 unreliable survive; our close → native 21 |
| our client MTU fallback (drop OCR1 > 1172) | connects at 1200 with native; 2.5 MiB delivered; our close → native 21 |
| native client MTU ladder (drop OCR1 > 548) | 1372×4, 1172×4, 548, connects at 576 |
| link blackholed | our client `Timeout` at its 4 s idle limit; native `ID_CONNECTION_LOST` (22) at ~10 s |
| wire shapes | Reply1/2, Accepted (96 B), ping 9 B / pong 17 B, strict ACK parse; native ping to us 1 ms |
| unconnected ping | 33-byte raw pong, empty payload |

## Report 10 inferences

| Inference | Verdict |
|---|---|
| Protocol 6, magic, no security/cookie | confirmed |
| MTU 1400 with 1400/1200/576 fallback | confirmed (4 tries per size) |
| 10 internal addresses | confirmed |
| Connected ping/pong 64-bit times | confirmed width; **refuted** byte order (LE) |
| ACK layout = stock `DS_RangeList` | records confirmed; **refuted** count order (LE) and **missing** u32 echoed time |
| Datagram header has no timestamps | **refuted**: u32 µs time in data datagrams and ACKs |
| Wire "essentially Bedrock minus Mojang's tweaks" | **refuted**: every integer is little-endian |
| Raw (empty) offline pong | confirmed |
| 10 s timeout | confirmed (~10 s) |
| Split limit ~4 MiB | managed-side only; native split 2.5 MiB both ways fine |

## Running

Proposed Taskfile entries (not added; Taskfile is owned elsewhere):

```yaml
  raknet:test:
    desc: rsf-raknet unit + driver tests
    cmds: [cargo test -q -p rsf-raknet]
  raknet:interop:
    desc: interop against the server's native RakNet.dll (headless, loopback, ~40 s; background it)
    env: { RSF_RAKNET_DLL: '{{.RUST_SERVER_DIR}}\RustDedicated_Data\Plugins\x86_64\RakNet.dll' }
    cmds: [cargo test -q -p rsf-raknet --test interop -- --ignored --nocapture]
```

## Open items

- Loss scenario is slow (34–40 s of a 90 s budget): native NACKs each reversed burst at once, so we resend much
  that would have arrived. Fine for correctness; tune if it flakes.
- The datagram time unit (µs) is read off native's increments; we only echo it, never trust it.
- Native internal-address list leaks host IPs; ours does not. A vanilla client ignores the list.
- App-layer encryption is out of scope.

## Transport choice

Default RakNet. Vanilla advertises `pt<ProtocolId>` (`ptrak`/`ptsw`) in its Steam gametags
(ServerMgr.cs:1825) and `server.netprotocol` says clients must match it (ConVar.Server.cs:1383). The
IL2CPP client holds both `Facepunch.Network.Raknet.Client` and `SteamNetworking.Client`; it most likely
picks the transport from the server's `pt` tag (server browser or an A2S query), falling back to RakNet
(inferred, not readable without IL2CPP dumping). So ours answers A2S_INFO with `ptrak`
(`rsf-server net/query.rs`; test: docs/server/REAL-CLIENT-JOIN.md § 4).
