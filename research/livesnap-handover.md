# fix-livesnap handover

Task (main): delete `persist::live_snapshot` once fix-detclocks7 landed (master 49d9186e5).

- Its last readers went with fix-livesig2 / fix-detclocks7; the PostServerLoad gates read
  `SpawnPins.live_save` (see research/livesig-handover.md).
- Removed the fn from persist/mod.rs; DEPLOYABLES-DEVICES.md's fog-machine line now names `live_save`.
- Byte-neutral: no caller, no behaviour change.
