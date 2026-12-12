"""Lanes without a generator yet: one TODO row each, naming the tool that would feed it (fleet-plan § 3.5)."""
from common import todo

MISSING = [
    ("B", "prefabs with skipped or fallback materials", "T3 census: batch `rsf-game --prefab <p> --material-report` over the map's and tap's prefabs"),
    ("B", "drawmatch missing / extra / wrong LOD", "capture G1 (RenderDoc allconsts export), then fidelity drawmatch"),
    ("H", "pose error per controller state", "capture G3 + T5 Animator reader + T6 posediff"),
    ("J", "effect prefabs by module decoded / simulated", "T3 census of ParticleSystem modules"),
    ("K", "SoundDefinitions referenced by effects and entities", "T3 census"),
]


def main():
    for lane, item, missing in MISSING:
        todo(lane, item, missing)


if __name__ == "__main__":
    main()
