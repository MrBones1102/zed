"""Generate fixtures/svg/large-map.svg, a deterministic stress test for SVG zoom.

The output is a ~6000x4000 "map" with many thousands of paths, so it is
expensive to rasterize whole and exceeds gpui's 8192px cap at modest zoom.
It is git-ignored; run `python fixtures/svg/make_large.py` to (re)create it.
"""

import math
import random
from pathlib import Path

WIDTH, HEIGHT = 6000, 4000
CONTOURS = 220
ROADS = 1500
LABELS = 600
SEED = 1729


def main() -> None:
    rng = random.Random(SEED)
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" '
        f'viewBox="0 0 {WIDTH} {HEIGHT}" font-family="sans-serif">',
        f'<rect width="{WIDTH}" height="{HEIGHT}" fill="#f1f5e9"/>',
        '<g fill="none" stroke="#a3b18a" stroke-width="0.8">',
    ]

    for index in range(CONTOURS):
        center_x = rng.uniform(0, WIDTH)
        center_y = rng.uniform(0, HEIGHT)
        base_radius = rng.uniform(40, 600)
        wobble = rng.uniform(0.05, 0.25)
        points = []
        for step in range(96):
            angle = step / 96 * math.tau
            radius = base_radius * (1 + wobble * math.sin(angle * rng.choice([3, 5, 7]) + index))
            points.append(
                f"{center_x + radius * math.cos(angle):.1f},{center_y + radius * math.sin(angle):.1f}"
            )
        out.append(f'<path d="M{" L".join(points)} Z"/>')
    out.append("</g>")

    out.append('<g fill="none" stroke="#6b7280" stroke-linecap="round">')
    for _ in range(ROADS):
        x, y = rng.uniform(0, WIDTH), rng.uniform(0, HEIGHT)
        segments = [f"M{x:.1f} {y:.1f}"]
        for _ in range(rng.randint(3, 9)):
            x += rng.uniform(-180, 180)
            y += rng.uniform(-180, 180)
            segments.append(f"Q{x + rng.uniform(-60, 60):.1f} {y + rng.uniform(-60, 60):.1f} {x:.1f} {y:.1f}")
        width = rng.choice([0.4, 0.8, 1.5, 3])
        out.append(f'<path stroke-width="{width}" d="{" ".join(segments)}"/>')
    out.append("</g>")

    out.append('<g fill="#1f2937">')
    for index in range(LABELS):
        size = rng.choice([4, 6, 9, 14])
        out.append(
            f'<text x="{rng.uniform(0, WIDTH):.0f}" y="{rng.uniform(0, HEIGHT):.0f}" '
            f'font-size="{size}">Site {index:03d}</text>'
        )
    out.append("</g></svg>")

    target = Path(__file__).with_name("large-map.svg")
    target.write_text("\n".join(out), encoding="utf-8")
    print(f"wrote {target} ({target.stat().st_size / 1_000_000:.1f} MB)")


if __name__ == "__main__":
    main()
