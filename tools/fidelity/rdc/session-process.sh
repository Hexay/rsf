# After-capture half of vanilla-session.sh (sourced; one tier's $RUN at a time): our frames,
# export of each capture, draw identification (shader-oracle runtime), per-pass diff, SUMMARY.md.

ours_phase() {
  say "ours: rsf-game on the same scenes (--dump-passes)"
  rm -rf "$RUN/ours"
  start_server "$RUN/server-ours.log" "$RUN/scenes.toml"
  timeout $((600 + NSCENES * 90)) "$BIN/rsf-game.exe" --connect "127.0.0.1:$PORT" --auth dev \
    --fidelity "$RUN/scenes.toml" --shot-dir "$RUN/ours" --dump-passes "${STATE_ARGS[@]}" --fov "$FOV" \
    > "$RUN/game.log" 2>&1 || echo "warning: rsf-game exit $? (see $RUN/game.log)"
  stop_server
}

# Offline, no server: camera, sky, exposure, grading and animation time from runtime.json.
replay_phase() {
  say "ours: rsf-game replaying the captures' inputs (--replay-capture)"
  rm -rf "$RUN/ours-replay"
  timeout $((600 + NSCENES * 90)) "$BIN/rsf-game.exe" --map "$MAP" --replay-capture "$RUN" \
    --shot-dir "$RUN/ours-replay" --dump-passes "${STATE_ARGS[@]}" > "$RUN/game-replay.log" 2>&1 \
    || echo "warning: rsf-game exit $? (see $RUN/game-replay.log)"
}

export_phase() {
  for cap in "$RUN"/rdc/*.rdc; do
    [ -f "$cap" ] || continue
    local scene; scene=$(basename "$cap" .rdc)
    say "export $scene ($EXPORT_DRAWS, targets $EXPORT_TARGETS)"
    if timeout 3600 "$BIN/fidelity.exe" rdc export "$cap" --out "$RUN/export/$scene" \
      --draws "$EXPORT_DRAWS" --targets "$EXPORT_TARGETS" > "$RUN/export-$scene.log" 2>&1; then
      grep -E "^exported|consts:" "$RUN/export-$scene.log" | tail -n 2
      [ "$KEEP_RDC" = 1 ] || rm -f "$cap"
    else
      echo "warning: export of $scene failed (kept $cap): $(tail -n 3 "$RUN/export-$scene.log")"
    fi
  done
}

runtime_phase() {
  local exports
  exports=$(ls -d "$RUN"/export/*/ 2>/dev/null | sed 's|/$||' | paste -sd, -)
  [ -n "$exports" ] || die "no exports under $RUN/export"
  say "runtime values (one identification pass over the install)"
  "$BIN/shader-oracle.exe" runtime --export "$exports" --out "$RUN/runtime.md" \
    --json "$RUN/runtime.json" > "$RUN/runtime.log" 2>&1 || echo "warning: runtime: $(tail -n 3 "$RUN/runtime.log")"
}

passes_phase() {
  local ours=$RUN/ours suffix=""
  [ "$REPLAY" = 1 ] && ours=$RUN/ours-replay suffix=-replay
  # Vanilla clip planes for the depth decode: _ProjectionParams = (flip, near, far, 1/far).
  local pp near far
  pp=$(grep -m1 -E '`_ProjectionParams` = ' "$RUN/runtime.md" 2>/dev/null | sed -E 's/.*= \(([^)]*)\).*/\1/')
  near=$(echo "$pp" | cut -d, -f2 | tr -d ' '); far=$(echo "$pp" | cut -d, -f3 | tr -d ' ')
  cp data/fidelity/passes.toml "$RUN/passes.toml"
  if [ -n "$near" ] && [ -n "$far" ]; then
    sed -i -e "s|^vanilla_near = .*|vanilla_near = $near|" -e "s|^vanilla_far = .*|vanilla_far = $far|" "$RUN/passes.toml"
  fi
  for d in "$RUN"/export/*/; do
    local scene; scene=$(basename "$d")
    say "passes $scene"
    "$BIN/fidelity.exe" passes "$RUN/export/$scene" "$ours" --scene "$scene" --map "$RUN/passes.toml" \
      --out "$RUN/export/$scene/passdiff$suffix" > "$RUN/passes$suffix-$scene.log" 2>&1
    grep -vE '^->|no-ours|no-vanilla' "$RUN/passes$suffix-$scene.log" | head -n 30
    "$BIN/shader-oracle.exe" scan --export "$RUN/export/$scene" --consts --shader Foliage \
      --field _BaseColor --reg ps:cb0:299 > "$RUN/foliage-$scene.txt" 2>&1
  done
}

summary() {
  local s=$RUN/SUMMARY.md
  {
    echo "# Vanilla RenderDoc session $(basename "$RUN") ($(sed -nE 's/^preset = "(.*)"/\1/p' "$RUN/scenes.toml"))"
    echo
    echo "- client build $(grep -E '"buildid"' "$RUST_DIR/../../appmanifest_252490.acf" | tr -dc 0-9)," \
      "$(grep -m1 -aE 'Protocol: ' "$CLIENT_LOG" 2>/dev/null | sed 's/.*|//')" \
      "$(grep -m1 -aE 'rrp.enabled' "$CLIENT_LOG" 2>/dev/null | sed 's/.*|//')"
    grep -qa '\[EAC\] Loading' "$CLIENT_LOG" 2>/dev/null &&
      echo "- client log has \"[EAC] Loading EasyAntiCheat\": RustClient.exe's bootstrap logs it in Facepunch's documented non-EAC mode too (informational)"
    echo "- client launch arguments: \`$RUST_ARGS\`"
    echo "- server: rsf-server ($MAP), fov $FOV, scenes $NSCENES, captures exported:" \
      "$(ls -d "$RUN"/export/*/ 2>/dev/null | wc -l)"
    echo "- post shaders identified (runtime.json):" \
      "$(grep -oE '"shader": ?"[^"]*(Bloom|Amplify|SharpenAndVignette|Post FX Stack|GodRays|SunShafts|LensDirt|Blur)[^"]*"' \
        "$RUN/runtime.json" 2>/dev/null | sed -E 's/.*"([^"]*)"$/\1/' | sort -u | paste -sd, -)"
    for d in "$RUN"/export/*/; do
      local sz aa; sz=$(tr -d ' \r\n' < "$d/passes.json" | grep -m1 -oE '"main_size":\[[0-9,]*\]')
      aa=$(grep -oiE '"label": "[^"]*(antialias|smaa|fxaa|taa|sharpen)[^"]*"' "$d/passes.json" | head -n 2 | tr '\n' ' ')
      echo "- $(basename "$d"): $sz${aa:+ — post AA/sharpen passes present: $aa}"
    done
    echo
    echo "## Per-pass diff (fidelity passes; reports in export/<scene>/passdiff or the logs)"
    for f in "$RUN"/passes-*.log; do
      echo; echo "### $(basename "$f" .log)"; echo '```'
      grep -vE '^->|no-ours|no-vanilla' "$f" | head -n 40; echo '```'
    done
    echo
    echo "## Foliage _BaseColor (shader-oracle scan, raw ps cb0[299])"
    for f in "$RUN"/foliage-*.txt; do
      echo; echo "### $(basename "$f" .txt)"; echo '```'; head -n 25 "$f"; echo '```'
    done
    echo
    sed 's/^# /## /' "$RUN/runtime.md" 2>/dev/null
  } > "$s"
  say "summary: $s"
}
