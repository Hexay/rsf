# Frame grid on the has-frames entries (fix-gridon, 2026-12-08)

Branch 2 of the frame-grid switch: the 108 entries that record `frames` but had no `frame_grid` (111 minus the opt-outs ai11-critters, deaths-npchits-s14, deaths-woundroll-s15).
Rule (main, 2026-12-08): switch an entry only if it PASSes on the grid and its cause set improves with nothing new or grown; judged by regress lines, never bytes (the grid renumbers frames).

## Result

- 26 PASS and no worse by numbers; of those 13 switched (causes only drop), 7 noise (numbers better, causes equal), 6 mixed (a new or grown cause). Noise and mixed stay off.
- 41 unchanged: off (nothing gained).
- 41 worse: off; grouped by first new cause below. Not traced on wall-clock captures: see research/gridon-handover.md § Fitted-to-free-clock suspects.

## Trial: free vs grid, master 3fb0d505c (differ, state≠, probes≠, causes)

```
# branch 2 grid trial, master 3fb0d505c: free vs RSF_REGRESS_FRAME_GRID=1 (differ, state, probes, causes)
ai12-hunt                          same      free PASS (8, 41, 0, 5) grid PASS (8, 41, 0, 5)
ai14-wolfpack                      same      free PASS (0, 60, 0, 0) grid PASS (0, 60, 0, 0)
ai6-roam                           worse     free PASS (0, 28, 0, 0) grid FAIL (0, 31, 0, 0)
animals-prewin-r5                  same      free PASS (0, 20, 0, 0) grid PASS (0, 20, 0, 0)
ballista-r10-tt                    same      free PASS (0, 20, 0, 0) grid PASS (0, 20, 0, 0)
ballista-r2-t1                     candidate free PASS (22, 117, 333, 21) grid PASS (20, 108, 106, 19)
ballista-r2-tt                     candidate free PASS (2, 22, 61, 1) grid PASS (2, 22, 0, 1)
ballista-r5-tt                     same      free PASS (0, 7, 0, 0) grid PASS (0, 7, 0, 0)
car-spawn-wear                     same      free PASS (0, 39, 0, 0) grid PASS (0, 39, 0, 0)
cassette-stick                     same      free PASS (0, 60, 0, 0) grid PASS (0, 60, 0, 0)
clocks3-loot-w7                    candidate free PASS (27, 186, 0, 24) grid PASS (26, 186, 0, 23)
clocks3-loot-w8                    worse     free PASS (60, 301, 0, 53) grid FAIL (60, 305, 0, 52)
clocks4-playerclocks-s2            worse     free PASS (18, 435, 0, 18) grid FAIL (18, 448, 0, 18)
clocks5-hunt-s1-tt                 candidate free PASS (93, 123, 2, 87) grid PASS (89, 123, 2, 83)
clocks5-hunt-s2-tt                 worse     free PASS (41, 107, 254, 34) grid FAIL (43, 103, 245, 36)
clocks5-hunt-s3-tt                 candidate free PASS (84, 245, 1610, 68) grid PASS (81, 245, 1387, 65)
clocks5-hunt-s4-tt                 candidate free PASS (11, 51, 4127, 10) grid PASS (11, 51, 3661, 10)
combat4-hurtparent-cond-r12        candidate free PASS (17, 31, 0, 1) grid PASS (17, 30, 0, 1)
corpse-gather-s1                   worse     free PASS (36, 400, 374, 31) grid FAIL (36, 412, 377, 31)
deaths2-carrepel-s31               worse     free PASS (86, 384, 0, 78) grid FAIL (87, 382, 0, 79)
deaths4-sleeperwound-s23           worse     free PASS (65, 98, 0, 58) grid FAIL (67, 96, 0, 60)
events27-halloween                 worse     free PASS (0, 24, 0, 0) grid FAIL (0, 25, 0, 0)
frames-animals-r10                 candidate free PASS (8, 260, 0, 7) grid PASS (8, 258, 0, 7)
frames-familiar-r12                candidate free PASS (0, 29, 0, 0) grid PASS (0, 28, 0, 0)
frames-herd-r9                     same      free PASS (0, 19, 0, 0) grid PASS (0, 19, 0, 0)
frames-hunt-r11                    candidate free PASS (29, 40, 0, 16) grid PASS (29, 39, 0, 16)
gather-herd-r1                     same      free PASS (0, 25, 0, 0) grid PASS (0, 25, 0, 0)
gather-herd3-r3                    worse     free PASS (0, 56, 0, 0) grid FAIL (2, 56, 0, 2)
gather-herdjoin-r2                 same      free PASS (2, 163, 0, 2) grid PASS (2, 163, 0, 2)
gather-herdjoin3-r4                same      free PASS (4, 67, 0, 3) grid PASS (4, 67, 0, 3)
gather8-animals-r1                 same      free PASS (2, 81, 0, 1) grid PASS (2, 81, 0, 1)
gather8-auto-s1                    worse     free PASS (18, 50, 1139, 17) grid FAIL (18, 50, 1242, 17)
gather8-auto-s12                   candidate free PASS (37, 94, 0, 29) grid PASS (36, 94, 0, 28)
gather8-auto-s3                    same      free PASS (11, 72, 0, 11) grid PASS (11, 72, 0, 11)
gather8-auto-s6                    same      free PASS (22, 127, 0, 21) grid PASS (22, 127, 0, 21)
gather8-auto-s8                    candidate free PASS (78, 387, 374, 75) grid PASS (78, 387, 335, 75)
gather8-gaps-calf-s1               same      free PASS (25, 101, 0, 22) grid PASS (25, 101, 0, 22)
gather8-gaps-s11                   candidate free PASS (30, 226, 0, 25) grid PASS (29, 226, 0, 24)
gather8-mutate-s10                 candidate free PASS (25, 56, 0, 21) grid PASS (25, 55, 0, 20)
gather8-mutate-s5                  same      free PASS (15, 61, 0, 10) grid PASS (15, 61, 0, 10)
gather8-reach-w1                   candidate free PASS (28, 59, 0, 28) grid PASS (28, 57, 0, 28)
gather8-siege-s2                   candidate free PASS (22, 62, 1531, 19) grid PASS (22, 58, 368, 19)
gather8-siege-s4                   candidate free PASS (17, 26, 3682, 15) grid PASS (17, 24, 2889, 15)
gather8-siege-s7                   worse     free PASS (22, 47, 2662, 21) grid FAIL (23, 47, 2120, 22)
gather8-siege-s9                   candidate free PASS (9, 30, 1841, 8) grid PASS (9, 30, 1717, 8)
herd2-savepose-r3                  same      free PASS (0, 22, 0, 0) grid PASS (0, 22, 0, 0)
herd2-savepose-r4                  same      free PASS (0, 23, 0, 0) grid PASS (0, 23, 0, 0)
hurt-chainsaw-s25                  worse     free PASS (23, 127, 0, 23) grid FAIL (23, 130, 0, 23)
hurt-fire-s33                      worse     free PASS (27, 95, 644, 25) grid FAIL (25, 110, 960, 23)
hurt2-helikill-s1                  worse     free PASS (36, 400, 374, 31) grid FAIL (36, 412, 377, 31)
inv4-droplos-s21                   worse     free PASS (31, 78, 0, 28) grid FAIL (31, 86, 0, 28)
inv4-partialname-s28               worse     free PASS (20, 95, 0, 16) grid FAIL (25, 106, 0, 21)
inv5-beartrap-s31                  worse     free PASS (39, 109, 0, 37) grid FAIL (42, 108, 0, 40)
inv5-weaponmod-s30                 worse     free PASS (24, 94, 0, 20) grid FAIL (22, 101, 0, 19)
io-devices-s10                     worse     free PASS (0, 79, 0, 0) grid FAIL (1, 79, 0, 1)
io-fuelgen-s10                     worse     free PASS (1, 14, 0, 1) grid FAIL (3, 14, 0, 3)
life5-tod                          worse     free PASS (30, 290, 0, 24) grid FAIL (30, 295, 0, 24)
livestock-agetimer                 same      free PASS (0, 27, 0, 0) grid PASS (0, 27, 0, 0)
livestock-firstsnap-r1             worse     free PASS (0, 45, 0, 0) grid FAIL (1, 35, 0, 1)
livestock-firstsnap-r2             same      free PASS (0, 58, 0, 0) grid PASS (0, 58, 0, 0)
livestock-firstsnap-r3             candidate free PASS (1, 54, 0, 1) grid PASS (1, 49, 0, 1)
livestock-herd-cond-r11            same      free PASS (5, 141, 0, 5) grid PASS (5, 141, 0, 5)
livestock-herd-graze-r15           same      free PASS (0, 12, 0, 0) grid PASS (0, 12, 0, 0)
livestock-herd-navtiles            same      free PASS (0, 17, 0, 0) grid PASS (0, 17, 0, 0)
livestock-herd-r3                  same      free PASS (0, 21, 0, 0) grid PASS (0, 21, 0, 0)
livestock-herd-r4                  same      free PASS (0, 57, 0, 0) grid PASS (0, 57, 0, 0)
livestock-hurtdraw-r14             same      free PASS (0, 19, 0, 0) grid PASS (0, 19, 0, 0)
livestock-npcsub-det               worse     free PASS (-1, -1, -1, -1) grid FAIL (-1, -1, -1, -1)
livestock-spawninit                worse     free PASS (2, 73, 0, 1) grid FAIL (3, 97, 0, 2)
metab-lifestory-s3                 worse     free PASS (15, 99, 1749, 12) grid FAIL (15, 98, 1756, 12)
misc15-familiarity-r3              same      free PASS (0, 23, 0, 0) grid PASS (0, 23, 0, 0)
mortar-r1-tt                       candidate free PASS (0, 13, 329, 0) grid PASS (0, 13, 0, 0)
mortar-r11-tt                      same      free PASS (0, 16, 514, 0) grid PASS (0, 16, 514, 0)
mortar-r12-t1                      candidate free PASS (5, 23, 1562, 5) grid PASS (5, 23, 1060, 5)
mortar-r12-tt                      candidate free PASS (1, 17, 35, 1) grid PASS (1, 17, 11, 1)
mortar-r3-t1                       worse     free PASS (5, 41, 6166, 5) grid FAIL (6, 37, 6167, 6)
mortar-r3-tt                       same      free PASS (1, 18, 4, 1) grid PASS (1, 18, 4, 1)
mortar-r6-t1                       candidate free PASS (9, 51, 1476, 8) grid PASS (9, 51, 786, 8)
mortar-r6-tt                       same      free PASS (1, 14, 911, 1) grid PASS (1, 14, 911, 1)
mount-dpvshallow                   worse     free PASS (22, 111, 0, 19) grid FAIL (22, 115, 0, 19)
mount-staletick                    worse     free PASS (21, 125, 2929, 19) grid FAIL (22, 125, 2929, 20)
mutate-r1-tt                       same      free PASS (2, 27, 0, 2) grid PASS (2, 27, 0, 2)
mutate-r2-t1                       worse     free PASS (66, 28, 0, 51) grid FAIL (67, 29, 0, 52)
mutate-r2-tt                       same      free PASS (0, 11, 0, 0) grid PASS (0, 11, 0, 0)
mutate-r3-t1                       candidate free PASS (12, 47, 4, 11) grid PASS (11, 47, 4, 10)
mutate-r3-tt                       same      free PASS (0, 29, 0, 0) grid PASS (0, 29, 0, 0)
mutate-r4-tt                       same      free PASS (4, 29, 0, 3) grid PASS (4, 29, 0, 3)
mutate-r5-t1                       worse     free PASS (42, 136, 0, 32) grid FAIL (43, 136, 0, 33)
mutate-r5-tt                       same      free PASS (0, 35, 0, 0) grid PASS (0, 35, 0, 0)
mutate-r6-tt                       same      free PASS (2, 22, 0, 1) grid PASS (2, 22, 0, 1)
occlseen-hunt-s2                   candidate free PASS (56, 158, 3235, 45) grid PASS (56, 156, 3145, 45)
occlseen-hunt-s3                   worse     free PASS (24, 65, 0, 22) grid FAIL (25, 65, 0, 23)
proj-water-s4                      worse     free PASS (21, 109, 4952, 21) grid FAIL (17, 108, 5230, 17)
proj2-anchortie                    worse     free PASS (21, 92, 2731, 18) grid FAIL (20, 96, 2632, 17)
proj2-pitchsetter                  worse     free PASS (24, 101, 5387, 23) grid FAIL (26, 100, 5025, 25)
rocket-spawn-ground                same      free PASS (0, 40, 0, 0) grid PASS (0, 40, 0, 0)
rotport-canrotate-s36              same      free PASS (22, 140, 0, 19) grid PASS (22, 140, 0, 19)
siege-spawn-r7-tt                  same      free PASS (0, 34, 0, 0) grid PASS (0, 34, 0, 0)
siege-wire-s1-t1                   same      free PASS (31, 107, 0, 28) grid PASS (31, 107, 0, 28)
siege-wire-s2-t1                   worse     free PASS (15, 52, 2368, 15) grid FAIL (13, 52, 2369, 13)
siege-wire-s3-t1                   worse     free PASS (15, 44, 2516, 14) grid FAIL (15, 45, 2413, 14)
siege-wire-s4-t1                   worse     free PASS (7, 45, 2733, 6) grid FAIL (8, 45, 2829, 6)
sja2-firespread-s35                candidate free PASS (137, 240, 4, 103) grid PASS (134, 238, 4, 101)
sja2-flamepin-s10                  worse     free PASS (83, 152, 0, 71) grid FAIL (86, 155, 0, 74)
sja3-npcshots-s25                  worse     free PASS (26, 91, 0, 22) grid FAIL (26, 91, 0, 22)
tapclock-saveclock-r2              worse     free PASS (1, 82, 0, 1) grid FAIL (1, 83, 0, 1)
thrown-rhib-s2                     worse     free PASS (66, 165, 0, 44) grid FAIL (67, 165, 0, 42)
vehicles-samdip2                   same      free PASS (0, 33, 0, 0) grid PASS (0, 33, 0, 0)
```

## The 26 candidates: cause sets (--keep 8 rerun)

```
SWITCH ballista-r2-t1                 gone 11 down 0 new 0 up 0
noise  ballista-r2-tt                 gone 0 down 0 new 0 up 0
SWITCH clocks3-loot-w7                gone 1 down 0 new 0 up 0
SWITCH clocks5-hunt-s1-tt             gone 4 down 0 new 0 up 0
MIXED  clocks5-hunt-s3-tt             gone 2 down 3 new 3 up 1
     new: message rpc rpc_reqremovecuffs extra destroy pistol_revolver.entity 1
     new: message rpc server_switchammoto missing console chat.add 1
     new: probe BallistaGun.ClampPitch 1
     up : probe ServerProjectile.DoMovement (4, 6)
noise  clocks5-hunt-s4-tt             gone 0 down 0 new 0 up 0
SWITCH combat4-hurtparent-cond-r12    gone 1 down 0 new 0 up 0
SWITCH frames-animals-r10             gone 0 down 2 new 0 up 0
SWITCH frames-familiar-r12            gone 0 down 1 new 0 up 0
SWITCH frames-hunt-r11                gone 1 down 0 new 0 up 0
SWITCH gather8-auto-s12               gone 1 down 0 new 0 up 0
noise  gather8-auto-s8                gone 0 down 0 new 0 up 0
SWITCH gather8-gaps-s11               gone 1 down 0 new 0 up 0
MIXED  gather8-mutate-s10             gone 2 down 0 new 0 up 1
     up : message ConsoleCommand extra destroy player (1, 2)
SWITCH gather8-reach-w1               gone 1 down 1 new 0 up 0
MIXED  gather8-siege-s2               gone 4 down 1 new 1 up 1
     new: message rpc moveitem extra destroy building_planner.entity 1
     up : probe ServerProjectile.DoMovement (2, 4)
SWITCH gather8-siege-s4               gone 2 down 0 new 0 up 0
noise  gather8-siege-s9               gone 0 down 0 new 0 up 0
SWITCH livestock-firstsnap-r3         gone 2 down 0 new 0 up 0
noise  mortar-r1-tt                   gone 0 down 0 new 0 up 0
MIXED  mortar-r12-t1                  gone 1 down 0 new 1 up 0
     new: message rpc server_switchammoto extra destroy 1
noise  mortar-r12-tt                  gone 0 down 0 new 0 up 0
MIXED  mortar-r6-t1                   gone 1 down 0 new 0 up 1
     up : probe ServerProjectile.DoMovement (3, 4)
SWITCH mutate-r3-t1                   gone 1 down 0 new 0 up 0
MIXED  occlseen-hunt-s2               gone 2 down 4 new 4 up 0
     new: message ConsoleCommand extra rpc bikeupdatesp 1
     new: message ConsoleCommand missing rpc bikeupdatesp 1
     new: message rpc broadcastsignalfromclient extra rpc bikeupdatesp 1
MIXED  sja2-firespread-s35            gone 1 down 4 new 0 up 1
     up : message ConsoleCommand extra rpc client_setjustattacked (17, 18)
SWITCH 13 ['ballista-r2-t1', 'clocks3-loot-w7', 'clocks5-hunt-s1-tt', 'combat4-hurtparent-cond-r12', 'frames-animals-r10', 'frames-familiar-r12', 'frames-hunt-r11', 'gather8-auto-s12', 'gather8-gaps-s11', 'gather8-reach-w1', 'gather8-siege-s4', 'livestock-firstsnap-r3', 'mutate-r3-t1']
```

## The 41 worse: first new cause on the grid

```
 3  state:player.basePlayer.currentLife.secondsSleeping
      clocks4-playerclocks-s2        t=1000000000.0 new  
      hurt-chainsaw-s25              t=1000000000.0 new  
      proj2-anchortie                t=1000000000.0 new  
 3  message rpc moveitem missing rpc signalfromserverex
      corpse-gather-s1               t=51.82 new  missing [rpc signalfromserverex(other)] extra []
      hurt2-helikill-s1              t=51.82 new  missing [rpc signalfromserverex(other)] extra []
      occlseen-hunt-s3               t=3.436 new  missing [rpc signalfromserverex(other)] extra []
 3  state:player.basePlayer.previousLife.secondsSleeping
      events27-halloween             t=1000000000.0 new  
      life5-tod                      t=1000000000.0 new  
      tapclock-saveclock-r2          t=1000000000.0 new  
 3  message rpc server_requesttrees missing rpc client_receivevalidmissionstates
      gather-herd3-r3                t=0.034 new  missing [rpc client_receivevalidmissionstates(own)] extra []
      inv4-partialname-s28           t=0.006 new  missing [rpc client_receivevalidmissionstates(own)] extra []
      mutate-r5-t1                   t=0.006 new  missing [rpc client_receivevalidmissionstates(own)] extra []
 2  message ConsoleCommand extra rpc client_batteringramupdate
      deaths2-carrepel-s31           t=6.27 new  missing [] extra [rpc client_batteringramupdate(other)]
      deaths4-sleeperwound-s23       t=0.006 new  missing [] extra [rpc client_batteringramupdate(other)]
 2  probe BallistaGun.UpdateManualAim
      gather8-siege-s7               t=98.891 new  BallistaGun.UpdateManualAim — this.pitchTransform.localRotation (also this.yawTransform.localRotation): vanilla [0.42905754, -0.000000014901
      mortar-r3-t1                   t=80.14 new  BallistaGun.UpdateManualAim — this.aimDir (also this.mountAnchor.position, this.pitchTransform.localRotation): vanilla [-0.32606688, -0.6548
 1  state:player.basePlayer.inventory.invBelt.temperature
      ai6-roam                       t=1000000000.0 new  
 1  state:simplechicken.entity.farmableAnimal.hunger
      clocks3-loot-w8                t=1000000000.0 new  
 1  message rpc trycreateteam extra rpc client_receiveteaminfo
      clocks5-hunt-s2-tt             t=20.656 new  missing [] extra [rpc client_receiveteaminfo(own)]
 1  message ConsoleCommand extra destroy fireball
      hurt-fire-s33                  t=2.115 new  missing [] extra [destroy fireball(other), destroy fireball(other)]
 1  message rpc rpc_enginetoggle extra update
      inv4-droplos-s21               t=61.049 new  missing [] extra [update(target)]
 1  message rpc serverrpc_underwearchange extra rpc client_batteringramupdate
      inv5-beartrap-s31              t=31.986 new  missing [] extra [rpc client_batteringramupdate(other)]
 1  message rpc serverfractionalreloadinsert missing spawn spear_wooden.entity
      inv5-weaponmod-s30             t=4.108 new  missing [spawn spear_wooden.entity] extra []
 1  message rpc rpc_makeconnection missing update
      io-devices-s10                 t=19.215 new  missing [update(target)] extra []
 1  message ConsoleCommand extra spawn building_planner.entity
      io-fuelgen-s10                 t=0.242 new  missing [] extra [spawn building_planner.entity]
 1  message ConsoleCommand extra rpc client_receivevalidmissionstates
      livestock-firstsnap-r1         t=0.12 new  missing [] extra [rpc client_receivevalidmissionstates(own)]
 1  message rpc server_requesttrees extra rpc client_receivevalidmissionstates
      livestock-npcsub-det           t=0.02 new  missing [] extra [rpc client_receivevalidmissionstates(own)]
 1  message ConsoleCommand extra spawn loot_barrel_1
      livestock-spawninit            t=39.896 new  missing [] extra [spawn loot_barrel_1]
 1  state:player.basePlayer.currentLife.secondsAlive
      mount-dpvshallow               t=1000000000.0 new  
 1  message ConsoleCommand extra spawn hemp-collectable
      mount-staletick                t=83.75 new  missing [] extra [spawn hemp-collectable, spawn wood-pile]
 1  state:relationship_manager.relationshipManager.relationships[].relations[].weight
      mutate-r2-t1                   t=1000000000.0 new  
 1  message rpc moveitem missing spawn pistol_revolver.entity
      proj-water-s4                  t=1.23 new  missing [spawn pistol_revolver.entity, spawn spear_wooden.entity] extra []
 1  probe ServerProjectile.DoMovement
      proj2-pitchsetter              t=31.372 grown  ServerProjectile.DoMovement — this.CurrentVelocity (also this.transform.position): vanilla [33.317398, -6.5188193, -2.8908768] (0x42054504 0
 1  state:player.basePlayer.currentLife.totalDamageTaken
      siege-wire-s3-t1               t=1000000000.0 new  
 1  message ConsoleCommand missing rpc updateditemcontainer
      siege-wire-s4-t1               t=33.416 grown  missing [rpc updateditemcontainer(own)] extra []
 1  message ConsoleCommand extra destroy
      sja2-flamepin-s10              t=6.586 new  missing [] extra [destroy(other), destroy(other), destroy(other), … 7 more]
 1  message ConsoleCommand missing rpc client_batteringramupdate
      thrown-rhib-s2                 t=39.458 new  missing [rpc client_batteringramupdate(other)] extra []
no cause: 4
      gather8-auto-s1 no new/grown cause (state/probe only)
      metab-lifestory-s3 no new/grown cause (state/probe only)
      siege-wire-s2-t1 no new/grown cause (state/probe only)
      sja3-npcshots-s25 no new/grown cause (state/probe only)
```

Regenerate: out/clocks/gridtrial.sh-style runs, free then RSF_REGRESS_FRAME_GRID=1 with --keep 8; tables from the regress logs and report.json triage.
