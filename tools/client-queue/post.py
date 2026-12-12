"""Lane F: post passes of research/client/post-stack.md (PostFXPass.Record order) with no trace in our post code.

Crude on purpose: a pass counts as loaded when its name pattern appears under SEARCHED.
"""
import re

from common import ROOT, row

SEARCHED = ["crates/rsf-game/src/post", "crates/rsf-game/src/lighting", "crates/rsf-game/assets/shaders"]
PASSES = [
    ("b TemporalAntiAliasingPass", r"temporal_?anti|\btaa\b"),
    ("c SubpixelMorphologicalAntiAliasingPass", r"smaa|subpixel_?morph"),
    ("d MotionBlurPass", r"motion_?blur"),
    ("e LogHistogramPass + AutoExposurePass", r"auto_?exposure|log_?histogram"),
    ("f ColorLutPass", r"color_?lut|color_?grading"),
    ("g BRP_BloomPass", r"bloom"),
    ("h UberPostPass", r"uber|chromatic_?aberration"),
    ("i BlurOptimizedPass", r"blur_?optimized"),
    ("j Final Post FX (FXAA)", r"fxaa"),
    ("k SharpenAndVignettePass", r"sharpen|vignette"),
]


def main():
    sources = [p for d in SEARCHED for p in (ROOT / d).rglob("*") if p.suffix in (".rs", ".wesl", ".wgsl")]
    text = "\n".join(p.read_text(encoding="utf-8", errors="replace") for p in sources)
    for name, pattern in PASSES:
        if not re.search(pattern, text, re.I):
            row("F", f"post pass {name}", f"no /{pattern}/ under {', '.join(SEARCHED)}",
                "Grep 'PostFXPass.Record' research/client/post-stack.md; tier-2 targets need capture G1")


if __name__ == "__main__":
    main()
