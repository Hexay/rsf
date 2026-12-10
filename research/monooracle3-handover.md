# fix-monooracle3 handover

All three branches sit on 02dedb70d (fix-monooracle2, held in wave 32 on bagpose-savedlaunch-s6); none
pushes before it lands. Old orders kept as fix-monooracle3-draft/-v1/-v2.

## Branches
- **fix-monooracle3** (/srv/agents/work/rf-monooracle3), one combined full A/B after wave 34
  (GATE_REMOTE allowed, coordinator): rsf-cast + Mathf.*ToInt; floatcast lint; Transform stubs;
  12 per-crate float->int site commits; sNaN wire quieting; Lerp/InverseLerp; clampsafe
  (MonoClamp + tools/clampcheck.py, 109 sites). Oracle numbers are plain `oracle check:` lines.
- **fix-flameclamp** (/srv/agents/work/rf-flameclamp): Oracle-Proof FlameTurret.MovementUpdate
  (vfuzz 800/800) + oracle DeployPort. porttags strict: tag FlameTurret.MovementUpdate only.
- **fix-lerpexact**: superseded (folded into fix-monooracle3); rsf-unity has no port coverage, so
  porttags --strict answers ALL for any mathf.rs change.

## Tools
- `tools/floatcast.sh [--list]`: float->int `as` in ported crates; `as-ok: <why>` exempts.
- `tools/clampcheck.py [--list]`: two-arg `.clamp(` with non-literal bounds; `clamp-ok: <why>` exempts.
- `mono-oracle convs N`: conv.* opcodes and `nanmove`. `vectors`/`vfuzz` reach rsf-io + rsf-deploy.

## Open
- vfuzz on rsf-deploy: the other DIFFs are harness artifacts. Freeze ref-id and prefab-constant
  fields, keep byte[] mutations in range (vfuzz.rs mutate_*), stub Animator.isInitialized.
- Stubs next by unlock: GameObject GetComponent family, Component.SendMessage,
  PhysicsScene.OverlapSphereNonAlloc, Animator.
- rsf-farm port needs truth plants (absent on devbox); rsf-server port pulls in the whole server.
- sNaN inside a raw Vector3: vanilla quiets on any component use, ours only in arithmetic.
