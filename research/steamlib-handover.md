# fix-steamlib handover

- Cause: devbox2 sets `CARGO_BUILD_BUILD_DIR` (/srv/agents/cache/cargo/…), so steamworks-sys's OUT_DIR (holding
  libsteam_api.so) is `<build-dir>/sim/build/steamworks-sys-*/out`, not `target/sim/build/…`.
- tools/steam-lib.sh <bin-dir> is the one lookup: puts the lib beside <bin-dir> from `<bin-dir>/build` or
  `<cargo metadata build_directory>/<profile>/build`, prints its path, exit 1 loudly. Callers:
  `Config::stage_steam_lib` (tools/botfarm/src/config.rs, repro/botfarm) and tools/replay-at.sh (archive).
- tools/ab-needed.sh builds this checkout's porttags (light, no lock) and refuses on failure; it no longer falls
  back to the main checkout's (stale: false ALL on fix-steamlib and fix-speed-mem). PORTTAGS=<bin> still overrides.
- Verified: fresh build with no lib in target/sim → `target/sim/botfarm repro up` staged it (port 29320, own clone),
  up in 75 / 91 s; `repro run data/repro/box-open.txt` 0/15 differ; down; clone removed. wave-tools-test 132 ok.
