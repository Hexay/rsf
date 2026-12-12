# fix-markerrot handover (2026-12-12)

## Change

- children/spawn.rs: a vending map marker template child spawns with identity rotation
  (VendingMachine.UpdateMapMarker's `CreateEntity(mapMarkerPrefab, position, Quaternion.identity)`),
  not its machine's rotation. A player machine's marker (deployable/display/vending_marker.rs
  `create`) already did.

## Evidence

- fix-invorder4 654aff3ed's live A/B: every rebuilt vending_mapmarker snapshot carried BaseEntity
  rot y=146.24 (ai12-hunt), and vanilla's tap has none (identity is omitted on the wire).
- It reaches the wire only when a marker snapshot is rebuilt after its first send (FullUpdate,
  UpdateMapMarker), so live entries whose markers are never rebuilt stay byte-same.

## Check

- `tools/ship.sh --det` (det rows rebuild markers); compare marker snapshots with
  scratch `markers.py`-style extraction against the entry's tap.jsonl.
