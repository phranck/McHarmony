"""Write the outline and the focus ring of every key into `buttons.json`, computed from the layout's geometry.

Usage:
    uv run --no-project --with shapely==2.2.0 python keypaths.py <renders directory>

`render.py` writes `buttons.json` with the canvas and the layer rectangles. This step adds `ringWidth` and, to every
button, its `outline` and its `ring`, as paths of cubic Bézier segments in @1x pixels (see `bezier.py`):

- `outline` is the key seen from above: the cap's outline with its notch and its hole cut out and its clip applied,
  as `generate.py` builds the cap, or the convex hull of a printed key's icon.
- `ring` is the centerline of the focus ring the app draws around a marked key, RING_GAP outside the outline and
  RING_WIDTH wide. Where another key comes closer than the ring needs, the ring is left open, so it never covers a
  neighbor. A key that would keep less than MIN_OUTSIDE_SHARE of its ring gets a closed ring just inside its edge.

It checks every path against the exact geometry and against the neighbors, prints what it measured, and leaves
`buttons.json` unchanged when a check fails.
"""

import json
import sys
from pathlib import Path

import numpy as np
import shapely
from shapely import affinity
from shapely.geometry import MultiPoint, Polygon

sys.path.insert(0, str(Path(__file__).resolve().parent))

import bezier  # noqa: E402
import layout  # noqa: E402
import pipeline  # noqa: E402
import shapes  # noqa: E402

#: Segments per quarter circle of a rounded corner while the outlines are computed. A 7.16 mm corner, the largest,
#: then stays within 0.0004 @1x pixels of its true arc.
FINE_CORNER_SEGMENTS = 128
#: Segments of a full circle while the outlines are computed, which keeps OK within 0.0003 @1x pixels of its circle.
FINE_CIRCLE_SEGMENTS = 512
#: Segments per quarter circle of the rounded corners an offset adds around a corner of an outline.
OFFSET_QUARTER_SEGMENTS = 64
#: Width of the focus ring's stroke, in @1x pixels. The window usually draws an @1x pixel 1.15 points large, which
#: makes the ring 1.5 points wide.
RING_WIDTH = 1.3
#: Gap between a key's edge and the inner edge of its focus ring, in @1x pixels, half a point in the usual window.
RING_GAP = 0.45
#: Share of its full length that a ring outside its key must keep after it is opened at the neighbors. A key below it
#: gets a closed ring inside its edge: OK, which the four way pad surrounds 1.2 @1x pixels away.
MIN_OUTSIDE_SHARE = 0.25
#: Shortest piece of an opened ring that is kept, in @1x pixels. A shorter piece would show as a speck between two
#: neighbors.
MIN_PIECE_LENGTH = 2.0
#: Spacing of the points along an outline or a ring that the fit follows, in @1x pixels.
SAMPLE_SPACING = 0.25
#: Largest distance between a fitted path and the points it follows, in @1x pixels.
FIT_TOLERANCE = 0.01
#: Largest allowed distance between a written path and the exact line it stands for, in @1x pixels: the outline for
#: an outline, the line at the ring's offset for a ring. The check evaluates CHECK_STEPS points per segment.
MAX_DEVIATION = 0.02
#: Points evaluated per cubic segment by the checks.
CHECK_STEPS = 64
#: Points closer than this, in @1x pixels, count as one point of a polyline.
DUPLICATE_DISTANCE = 1e-6
#: Number of the arguments every run needs: the renders directory.
REQUIRED_ARGUMENTS = 1


def key_region(key):
    """Return the area a key covers seen from above, in model millimeters.

    A cap key's area is its outline, less its hole and its notch, cut to its
    clip, as `generate.py` builds the cap. A printed key's area is the convex
    hull of its icon, whose components are filled areas.
    """
    if key.kind is layout.KeyKind.PRINTED:
        return MultiPoint([point for component, _material in key.labels for point in component.outline]).convex_hull
    shape = key.shape
    region = Polygon(shape.outline(0.0))
    if shape.hole:
        region = region.difference(Polygon(shape.hole()))
    if shape.notch:
        region = region.difference(Polygon(shape.notch(0.0)))
    if key.clip:
        region = region.intersection(Polygon(key.clip))
    return region


def key_regions(document):
    """Return the area of every key of the layout in @1x pixels of the document's canvas, by key id."""
    shapes.CORNER_SEGMENTS = FINE_CORNER_SEGMENTS
    shapes.CIRCLE_SEGMENTS = FINE_CIRCLE_SEGMENTS
    scale = document["pixelsPerMillimeter"]
    center_x = document["imageSize"]["width"] / 2
    center_y = document["imageSize"]["height"] / 2
    # x grows to the right in both, y grows upward in the model and downward in the image.
    to_canvas = [scale, 0.0, 0.0, -scale, center_x, center_y]
    return {key.id: affinity.affine_transform(key_region(key), to_canvas) for key in layout.keys()}


def polyline(line):
    """Return the points of a line or a ring, SAMPLE_SPACING apart or closer, without a repeated closing point."""
    points = np.asarray(shapely.segmentize(line, SAMPLE_SPACING).coords)
    keep = np.concatenate([[True], np.hypot(*np.diff(points, axis=0).T) > DUPLICATE_DISTANCE])
    points = points[keep]
    if line.is_ring:
        points = points[:-1]
    return points


def ring_lines(region, others):
    """Return the centerline of a key's focus ring as pairs of a line and whether it is closed.

    @param region: the key's area.
    @param others: the area of every other key together.
    """
    offset = RING_GAP + RING_WIDTH / 2
    full = region.buffer(offset, quad_segs=OFFSET_QUARTER_SEGMENTS).exterior
    blocked = others.buffer(offset, quad_segs=OFFSET_QUARTER_SEGMENTS)
    if not full.intersects(blocked):
        return [(full, True)]
    merged = shapely.line_merge(full.difference(blocked))
    pieces = [piece for piece in getattr(merged, "geoms", [merged]) if piece.length >= MIN_PIECE_LENGTH]
    if sum(piece.length for piece in pieces) < full.length * MIN_OUTSIDE_SHARE:
        return [(region.buffer(-offset, quad_segs=OFFSET_QUARTER_SEGMENTS).exterior, True)]
    return [(piece, False) for piece in pieces]


def path_points(path):
    """Return CHECK_STEPS points per segment of a path as shapely points."""
    return shapely.points(np.asarray(bezier.flatten(path, CHECK_STEPS)))


def check_key(key_id, region, others, outline, rings):
    """Print what one key's paths measure and return its problems, empty when every check passes.

    The outline must stay within MAX_DEVIATION of the key's edge. Every point
    of a ring must lie RING_GAP + RING_WIDTH / 2 from the key's edge within
    MAX_DEVIATION, and its stroke must stay at least RING_GAP, less
    MAX_DEVIATION, away from every other key.
    """
    edge = region.exterior
    outline_deviation = float(shapely.distance(edge, path_points(outline)).max())
    ring_points = shapely.points(np.vstack([np.asarray(bezier.flatten(ring, CHECK_STEPS)) for ring in rings]))
    offset = RING_GAP + RING_WIDTH / 2
    ring_deviation = float(np.abs(shapely.distance(edge, ring_points) - offset).max())
    clearance = float(shapely.distance(others, ring_points).min()) - RING_WIDTH / 2
    inside = bool(shapely.contains(region, ring_points).all())
    form = "inside" if inside else ("closed" if rings[0]["closed"] else f"open, {len(rings)} pieces")
    print(
        f"  {key_id:<12} outline {len(outline['curves']):>3} curves, off by {outline_deviation:.4f}  "
        f"ring {form}, {sum(len(ring['curves']) for ring in rings)} curves, off by {ring_deviation:.4f}, "
        f"{clearance:.3f} from the nearest other key"
    )
    problems = []
    if outline_deviation > MAX_DEVIATION:
        problems.append(f"outline of {key_id}")
    if ring_deviation > MAX_DEVIATION:
        problems.append(f"ring of {key_id}")
    if clearance < RING_GAP - MAX_DEVIATION:
        problems.append(f"ring of {key_id} comes too close to another key")
    return problems


def main():
    """Compute, check and write the paths of every key."""
    args = sys.argv[1:]
    if len(args) != REQUIRED_ARGUMENTS:
        sys.exit(__doc__)
    path = Path(args[0]) / pipeline.BUTTONS_FILE
    document = json.loads(path.read_text())
    regions = key_regions(document)
    ids = [button["id"] for button in document["buttons"]]
    if sorted(ids) != sorted(regions):
        sys.exit(f"buttons.json lists {sorted(ids)}, the layout {sorted(regions)}")
    print(f"paths in @1x pixels, ring width {RING_WIDTH}, gap {RING_GAP}, allowed deviation {MAX_DEVIATION}")
    problems = []
    for button in document["buttons"]:
        key_id = button["id"]
        region = regions[key_id]
        others = shapely.union_all([other for other_id, other in regions.items() if other_id != key_id])
        button["outline"] = bezier.fit_path(polyline(region.exterior), True, FIT_TOLERANCE)
        button["ring"] = [
            {"closed": closed, **bezier.fit_path(polyline(line), closed, FIT_TOLERANCE)}
            for line, closed in ring_lines(region, others)
        ]
        problems.extend(check_key(key_id, region, others, button["outline"], button["ring"]))
    if problems:
        sys.exit("failed: " + ", ".join(problems))
    written = {name: value for name, value in document.items() if name not in ("ringWidth", "buttons")}
    written["ringWidth"] = RING_WIDTH
    written["buttons"] = document["buttons"]
    path.write_text(json.dumps(written, indent=2) + "\n")
    print("all checks passed")


if __name__ == "__main__":
    main()
