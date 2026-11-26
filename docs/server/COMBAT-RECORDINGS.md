# Combat: what vanilla captures must contain

Part of docs/server/COMBAT.md. All on local vanilla 26139947, both connections captured
(`tools/tap-run.ps1`, docs/corpus/CORPUS.md); record the second account's userid in CORPUS.md.

## Melee PvP (damage model)

Two players (the second account: a real or headless client), `server.corpsedespawn` default:

1. Rock hits from A on B: one each on torso (spine), head and a leg, ≥ 1.3 s apart — health,
   `TakeDamageHit`, `DirectionalDamage`, `HitNotify`, `SetHostileLength`, flinch signals, the
   headshot effect, `UpdateMetabolism` (bleeding from a bow/spear/salvaged sword hit too).
2. B wearing wood helmet and wood jacket (or roadsign/metal facemask), the same hits — health and
   the `UpdatedItemContainer` condition loss.
3. Hits until B is downed (crawling: `CLIENT_GetWoundedInformation`, the dropped active item,
   the Wounded/crawling snapshot), then: (a) one more hit kills; (b) in a second life, left to
   bleed out / recover past 50 s.
4. B's death screen: `OnDied`, `OnRespawnInformation` (previous life), the corpse spawn and its
   snapshot, then B's `respawn` console command and the new life's join traffic; A walking
   up to the corpse and opening it (RPC_LootCorpse).
5. A gun kill: a headshot (no wounding) and a body shot.
6. Structures: a twig and a wood wall hit from both sides (DirectionProperties soft side),
   destroyed (gibs, debris, collapse of what it supported, `SetHostileLength`).

## Guns

The shooter a real client, not a moderator (vanilla still runs the AntiHack checks for admins,
but admin noclip changes the movement corrections around them):

1. Crafted or given guns with **inventory ammo**: a full `StartReload` → `Reload`, a reload started
   while empty, `SwitchAmmoTo` (e.g. rifle → HV), `unload_ammo`, a pistol or bolt (semi-auto,
   different repeat delay) and a shotgun (several projectiles per `CLProject`).
2. Shots that **hit the other player** at three ranges (< 20 m, 20–100 m, > 100 m: damage falloff),
   on head, chest and limbs, with and without armour, until wounded, then killed.
3. Shots at a moving target (strafing/jumping: tick-history distance) and while the shooter moves.
4. Hits on building blocks of several grades and a deployable (penetration), a bullet
   through a thin wood wall into something behind it (two `OnProjectileAttack` of one id),
   ricochets off metal/stone (`OnProjectileRicochet`), and a water hit.
5. Long shots with several `OnProjectileUpdate`s (bullet drop over > 150 m).
6. Optionally a deliberately bad shot: firing during the reload animation, or after a holster swap
   (deploy cooldown), to pin vanilla's refusals.

## Bows, throws, explosives (W2)

The attacker not a moderator:

1. Hunting bow: craft/give arrows, `BowReload`, shots at B (chest, head, leg) and at the ground,
   one into a wall; walk to the arrows and pick them up (stuck flag, parent bone in the snapshot,
   broken ones' gib); a crossbow reload and shot.
2. Throws: the rock and a wooden spear thrown at the ground, at a wall and at B; pick them up
   (the condition loss, where a loose one comes to rest), a throw that misses
   everything (no OnProjectileAttack).
3. Melee on B with rock, spear and a salvaged sword, with and without a wood jacket/helmet.
4. Explosives, near a twig/wood/stone/metal wall and a foundation with a wall on it: C4 placed
   (DoDrop) and thrown, satchels placed and thrown (stuck on the wall, on the ground, on B;
   Client_ThrowResult/Client_BodyVelocity, the fuse flags), at least one dud (relit by pickup and
   picked up), beancans (bounce effect, ground blast), B standing 1, 2 and 4 m away (player
   damage falloff, death without wounding), a block destroyed and what it held collapsing.
5. Rocket launcher: reload, rockets into a wall, the ground and the air past their fuse; B within
   the blast radius.
