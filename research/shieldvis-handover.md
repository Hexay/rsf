# fix-shieldvis handover

## Fix
- `PlayerInventory.UpdatedVisibleHolsteredItems` adds a held entity only if `!IsShield ||
  containerWear.itemList.Contains(item)` (decomp PlayerInventory.cs:438). Ours showed every shield
  on BACK_SHIELD; a belt/main shield then dropped limitNetworking + Disabled and was networked to
  every subscriber (vanilla: owner only). crates/rsf-server/src/entity/holster.rs
  `updated_visible_holstered_items` now skips shields outside wear (`WEAR` = containers[2]).

## How it was found
- occlseen-hunt-s3 join duplicates (out/clocks/joindup.py, dupdetail.py, readyuids.py): 7 of 14
  extras were uid 32934, a reinforcedwoodshield.entity of player 25020 (Entity field 10 = parent,
  field 16 = heldEntity.itemUID). Vanilla sent it only on its owner's rejoins, flags 0x40.

## Results
- Full A/B vs d3b1d25f0 (run dir rf-shieldvis/out/ab-runs/20261205-122543-398862): 24 changed,
  23 PASS and better, gather8-auto-s8 accepted (state≠ +3, see below).
- occlseen-hunt-s2/-s3 vs da79932a0 (out/ab-runs/20261208-121807-1880745): s3 differ 28→24,
  s2 87→76; join extras on s3 18→11.

## Open
- gather8-auto-s8: vanilla's pickup equips a wearable to invWear (GetIdealPickupContainer's
  equipOnPickup branch); ours' item/give.rs `ideal_pickup_container` lacks it (TODO), so the
  shield lands on the belt. Owner fix-queue.
- `PlayerInventory.AddBackpackContentsToList` unported (backpack contents in the holster pass);
  0 regress entries save holsterable backpack contents (out/clocks/bpholster.py).
- occlseen-hunt-s3's other extras: 3 player-pair duplicates (24101, 24208), 4 held
  spears/revolvers sent once by vanilla and twice by ours at joins 11/12/25; not traced.
- Tool: out/clocks/entsends.py <entry dir> <uid> [label=ours.jsonl…] lists one entity's
  flags/parent/bone changes per send.
