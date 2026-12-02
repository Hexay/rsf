# fix-steamlib handover

- Cause: devbox2 sets `CARGO_BUILD_BUILD_DIR` (/srv/agents/cache/cargo/…), so steamworks-sys's OUT_DIR (holding
  libsteam_api.so) is `<build-dir>/sim/build/steamworks-sys-*/out`, not `target/sim/build/…`.
  `Config::stage_steam_lib` (tools/botfarm/src/config.rs) looked only under `<bin_dir>/build` and erred.
- Fix: it also searches `<cargo metadata build_directory>/<profile>/build`.
- Verified: fresh rf-steamlib build (no lib in target/sim) → `target/sim/botfarm repro up` staged it and came up
  in 75 s on clone rust-builds/26139947-steamlib, port 29320; a `repro run data/repro/box-open.txt` followed.
- Not fixed, same cause: tools/replay-at.sh:54 `cp $wt/target/sim/libsteam_api.so` fails silently, so
  out/bin/<sha>/ archives lack the lib until botfarm stages it in that worktree.
