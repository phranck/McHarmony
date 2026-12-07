"""Write the Forma model of the Touch and the key list for the render script.

Usage: python3 generate.py <build directory>

The model goes to `touch.forma` and the key list to `keys.json`, both
generated from `layout.py` and `glyphs.py`. Neither file is edited by hand.
"""

import json
import math
import sys
from itertools import pairwise
from pathlib import Path

import glyphs
import layout as L
from shapes import DUPLICATE_POINT_DISTANCE, counterclockwise, rounded_rect

#: File names inside the build directory.
MODEL_FILE = "touch.forma"
KEY_LIST_FILE = "keys.json"

#: Height above every part, so cutters always pass through the top.
CUTTER_TOP_Z = 25.0
#: Extra reach of a cutter past the surfaces it cuts, so no cutter face is coplanar with a face of its target.
CUTTER_MARGIN = 1.0
#: Rounding segments of the top edge of a key cap and of the top face.
EDGE_SEGMENTS = 8
FACE_EDGE_SEGMENTS = 5
#: Smoothing angle for shading: faces meeting at a smaller angle are shaded as one curved surface.
SMOOTH_ANGLE = 35
#: Smoothing angle of the key caps. It lies below the 5.6 degrees between a cap's flat top and the first of its
#: EDGE_SEGMENTS rounding steps, so the top keeps one normal: blending it with the rounding would tilt the long
#: triangles of the top and shade them in visible wedges. The steps stay as facets 0.12 mm long, under two pixels even
#: at @5x, and the far smaller angles between the facets of a bent rocker top are still smoothed.
CAP_SMOOTH_ANGLE = 5
#: A stroke corner sharper than this, in degrees, ends one tube and starts the next, with a sphere at the joint.
JOINT_ANGLE_DEG = 12
#: Depth of a stroke's center below the surface, so no tube vertex lies in the surface plane.
INK_SINK = 0.013
#: Radius of a dot, such as the dot of an i, relative to the stroke radius.
DOT_SCALE = 1.35
#: A filled ink area reaches this far below its surface and as far above it as a flattened stroke, so filled and
#: stroked labels stand equally high.
FILL_DEPTH = 0.05
FILL_RISE = L.INK_STROKE_RADIUS * L.INK_FLATTENING - INK_SINK
#: Segments of the cylinder that shapes the top of the grip. 256 keep its 40 mm radius within 0.003 mm.
GRIP_CYLINDER_SEGMENTS = 256
#: Height of the grip cylinder's crest above the face top, so no face of the cylinder lies in the plane of the top.
#: The grip stays level with the face for about a millimeter below the crest, where the cylinder is still higher.
GRIP_CREST_RISE = 0.02
#: Distance by which the block above the grip crest reaches below the crest. The cylinder there is still above the face
#: top, so the block's side runs through the cylinder rather than along its crest line.
GRIP_BLOCK_OVERLAP = 0.5
#: Decimals of every length in the model, a tenth of a micrometer.
LENGTH_DECIMALS = 4


def number(value):
    """Format a length with LENGTH_DECIMALS decimals and no trailing zeros."""
    text = f"{value:.{LENGTH_DECIMALS}f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def points2d(points):
    """Format an outline as a Forma list of 2D points."""
    return "[" + ",".join(f"({number(x)},{number(y)})" for x, y in points) + "]"


def points3d(points, z=0.0):
    """Format a stroke as a Forma list of 3D points at height `z`."""
    return "[" + ",".join(f"({number(x)},{number(y)},{number(z)})" for x, y in points) + "]"


def material(mat):
    """Format the Forma call that gives a part the material `mat`."""
    r, g, b = mat.rgb()
    return (
        f'mat("{mat.name}",color=({number(r)},{number(g)},{number(b)}),'
        f"metallic={number(mat.metallic)},roughness={number(mat.roughness)})"
    )


def prism(outline, z0, z1):
    """Format an extrusion of an outline between two heights."""
    return f"extrude2d({points2d(counterclockwise(outline))},{number(z0)},{number(z1)})"


def heading_change(before, point, after):
    """Return how many degrees a stroke turns at `point`, from 0 (straight on) to 180 (back)."""
    heading_in = math.atan2(point[1] - before[1], point[0] - before[0])
    heading_out = math.atan2(after[1] - point[1], after[0] - point[0])
    return abs((math.degrees(heading_out - heading_in) + 180) % 360 - 180)


def without_repeats(stroke):
    """Return the stroke without consecutive points that coincide, as where an arc meets a line.

    A closed stroke ends exactly on its first point. Forma's tube treats a
    path as closed only when its ends are equal, and two ends that differ in
    the last printed decimal read as a path that folds back on itself.
    """
    result = [stroke[0]]
    for point in stroke[1:]:
        if math.dist(point, result[-1]) > DUPLICATE_POINT_DISTANCE:
            result.append(point)
    if len(stroke) > 2 and math.dist(stroke[0], stroke[-1]) <= DUPLICATE_POINT_DISTANCE:
        result[-1] = result[0]
    return result


def split_at_corners(stroke):
    """Split a stroke into pieces that turn gently, and return the pieces and the points that need a round joint.

    A tube cannot follow a sharp turn between short segments, so every corner
    sharper than JOINT_ANGLE_DEG ends one tube and starts the next. A sphere at
    each corner and at each open end rounds the stroke there.
    """
    corners = [
        index
        for index in range(1, len(stroke) - 1)
        if heading_change(stroke[index - 1], stroke[index], stroke[index + 1]) > JOINT_ANGLE_DEG
    ]
    bounds = [0] + corners + [len(stroke) - 1]
    pieces = [stroke[first : last + 1] for first, last in pairwise(bounds)]
    closed = len(stroke) > 2 and math.dist(stroke[0], stroke[-1]) <= DUPLICATE_POINT_DISTANCE
    joints = [stroke[index] for index in corners] + ([stroke[0]] if closed else [stroke[0], stroke[-1]])
    return pieces, joints


def stroke_ink(component, top_z):
    """Format a `Strokes` component as one flat ink solid on a surface at `top_z`."""
    radius = number(L.INK_STROKE_RADIUS)
    pieces = []
    joints = []
    for stroke in component.strokes:
        if len(stroke) == 1:
            x, y = stroke[0]
            pieces.append(f"sphere({number(L.INK_STROKE_RADIUS * DOT_SCALE)}) | move({number(x)},{number(y)},0)")
            continue
        stroke_pieces, stroke_joints = split_at_corners(without_repeats(stroke))
        pieces.extend(f"tube({points3d(piece)},r={radius})" for piece in stroke_pieces)
        joints.extend(point for point in stroke_joints if point not in joints)
    text = pieces[0] + "".join(f" | add({piece})" for piece in pieces[1:])
    if joints:
        text += f" | add(sphere({radius}),at={points3d(joints)})"
    return f"{text} | scale(1,1,{number(L.INK_FLATTENING)}) | move(0,0,{number(top_z - INK_SINK)})"


def fill_ink(component, low_z, high_z):
    """Format a `Fill` component as a flat ink plate in a surface that lies between `low_z` and `high_z` under it.

    On a flat key both are the key's top. On a rocker the plate reaches
    FILL_DEPTH below the lowest and FILL_RISE above the highest point of the
    top under it, so it shows everywhere; seen from straight above, a flat
    plate looks the same as one that follows the dip.
    """
    return prism(component.outline, low_z - FILL_DEPTH, high_z + FILL_RISE)


def half_of_bent_cap(clip, split_y):
    """Format the cut that keeps one half of a bent rocker cap.

    A boolean with the clip rectangle fails on the dense mesh that bending
    leaves, so the half is cut off with an exact plane at the cap's middle.

    @param clip: the key's clip, a `layout.half_clip` rectangle whose lower or upper edge lies on `split_y`.
    @param split_y: y of the cap's middle, where the rectangle splits it.
    @returns: the Forma step that keeps the side of the plane the rectangle covers.
    """
    if min(y for _, y in clip) >= split_y - DUPLICATE_POINT_DISTANCE:
        return f" | bisect(normal=(0,-1,0),offset={number(-split_y)})"
    return f" | bisect(normal=(0,1,0),offset={number(split_y)})"


def surface_z(key, y):
    """Return the height of a key's top at `y`: its `top_z`, less the dip of a rocker top there."""
    return key.top_z - (key.shape.top_offset(y) if key.shape else 0.0)


def top_extreme_ys(key, box):
    """Return the y values where a key's top is highest or lowest under a component's bounds `box`.

    A rocker top is lowest in the middle of its cap and rises toward both
    ends, so the extremes lie at the ends of the box and, where the box spans
    the middle, there. A flat top has the same height everywhere.
    """
    dip = key.shape.dip() if key.shape else None
    ys = [box[1], box[3]]
    if dip and box[1] < dip[0] < box[3]:
        ys.append(dip[0])
    return ys


def bounds(component):
    """Return (x0, y0, x1, y1) around every point of a glyph component, widened by the ink radius."""
    if isinstance(component, glyphs.Fill):
        points = component.outline
    else:
        points = [point for stroke in component.strokes for point in stroke]
    margin = L.INK_STROKE_RADIUS * DOT_SCALE
    return (
        min(x for x, _ in points) - margin,
        min(y for _, y in points) - margin,
        max(x for x, _ in points) + margin,
        max(y for _, y in points) + margin,
    )


def overlap(box, clip):
    """Tell how a component's bounds relate to an axis-aligned clip rectangle: "inside", "outside" or "across".

    Every clip that cuts a labeled key is a rectangle (`layout.half_clip`), so its bounds are the rectangle itself.
    """
    x0, y0 = min(x for x, _ in clip), min(y for _, y in clip)
    x1, y1 = max(x for x, _ in clip), max(y for _, y in clip)
    if box[0] >= x0 and box[2] <= x1 and box[1] >= y0 and box[3] <= y1:
        return "inside"
    if box[2] <= x0 or box[0] >= x1 or box[3] <= y0 or box[1] >= y1:
        return "outside"
    return "across"


class Model:
    """Collects the Forma statements of the model and the key list."""

    def __init__(self):
        """Start with the header lines and empty collections."""
        #: The Forma statements in order.
        self.lines = ["# Generated by generate.py from layout.py and glyphs.py. Do not edit.", 'units("mm")']
        #: Names of the helper solids cut out of the top face: key holes and printed labels.
        self.face_cutters = []
        #: Hole definitions already emitted, so keys that share a cap share one hole.
        self.holes = []
        #: The key list for the render script.
        self.key_list = []

    def emit(self, line):
        """Append one statement to the model."""
        self.lines.append(line)

    def add_labels(self, key):
        """Emit the ink solids of a key as helpers and return their names with their materials.

        A label component that lies outside the key's clip belongs to the other
        half of a shared cap and is left out; one that crosses the clip is cut
        to it. On a rocker, whose top dips, a stroke sits at the height of the
        top under its middle, and a filled component spans the heights of the
        top under it.
        """
        helpers = []
        for index, (component, mat) in enumerate(key.labels):
            box = bounds(component)
            if isinstance(component, glyphs.Fill):
                heights = [surface_z(key, y) for y in top_extreme_ys(key, box)]
                ink = fill_ink(component, min(heights), max(heights))
            else:
                ink = stroke_ink(component, surface_z(key, (box[1] + box[3]) / 2))
            if key.clip:
                relation = overlap(box, key.clip)
                if relation == "outside":
                    continue
                if relation == "across":
                    ink += f" | intersect({prism(key.clip, key.bottom_z - CUTTER_MARGIN, CUTTER_TOP_Z)})"
            helper = f"_l_{key.id}_{index}"
            self.emit(f"{helper} = {ink}")
            helpers.append((helper, mat))
        return helpers

    def add_label_parts(self, key, helpers):
        """Emit the visible label parts of a key from its helpers and return their names."""
        parts = []
        for helper, mat in helpers:
            part = helper.replace("_l_", "label_", 1)
            self.emit(f"{part} = {helper} | smooth(angle={SMOOTH_ANGLE}) | {material(mat)}")
            parts.append(part)
        return parts

    def add_hole(self, key):
        """Emit the hole a key cap needs in the face, once per shared cap."""
        clearance = L.KEY_CLEARANCE
        outline = key.shape.outline(clearance)
        notch = key.shape.notch(clearance) if key.shape.notch else None
        if (outline, notch) in self.holes:
            return
        self.holes.append((outline, notch))
        name = f"_hole_{key.id}"
        statement = f"{name} = {prism(outline, L.KEY_HOLE_FLOOR_Z, CUTTER_TOP_Z)}"
        if notch:
            statement += f" | cut({prism(notch, L.KEY_HOLE_FLOOR_Z - CUTTER_MARGIN, CUTTER_TOP_Z + CUTTER_MARGIN)})"
        self.emit(statement)
        self.face_cutters.append(name)

    def add_cap_key(self, key):
        """Emit a key with its own cap, its labels and its hole, and return the part names, cap first.

        A rocker's cap is built a dip lower and then bent along y around its
        middle, which lifts its ends back to `top_z` and leaves the middle the
        dip lower. A bent cap keeps its top under its labels: a boolean with
        the labels fails on the dense mesh bending leaves, and the labels reach
        above the top, so they hide the cap under them in every view from above.
        """
        dip = key.shape.dip()
        depth = dip[3] if dip else 0.0
        cap = (
            f"{prism(key.shape.outline(0.0), key.bottom_z - depth, key.top_z - depth)}"
            f" | bevel(top_rim,{number(key.edge_radius)},segs={EDGE_SEGMENTS})"
        )
        low, high = key.bottom_z - depth - CUTTER_MARGIN, key.top_z + CUTTER_MARGIN
        if key.shape.hole:
            cap += f" | cut({prism(key.shape.hole(), low, high)})"
        if key.shape.notch:
            cap += f" | cut({prism(key.shape.notch(0.0), low, high)})"
        if dip:
            # Bending comes after the hole and the notch, because booleans fail on the mesh it leaves. It moves their
            # walls along y by less than 0.1 mm.
            cap += f' | deform("bend",axis=y,angle={number(dip[2])})'
        helpers = self.add_labels(key)
        if key.clip and dip:
            cap += half_of_bent_cap(key.clip, dip[0])
        elif key.clip:
            cap += f" | intersect({prism(key.clip, low, high)})"
        if not dip:
            cap += "".join(f" | cut({helper})" for helper, _mat in helpers)
        self.emit(f"key_{key.id} = {cap} | smooth(angle={CAP_SMOOTH_ANGLE}) | {material(key.material)}")
        self.add_hole(key)
        return [f"key_{key.id}"] + self.add_label_parts(key, helpers)

    def add_printed_key(self, key):
        """Emit the labels of a key printed on the face, and return their part names."""
        helpers = self.add_labels(key)
        self.face_cutters.extend(helper for helper, _mat in helpers)
        return self.add_label_parts(key, helpers)

    def add_keys(self):
        """Emit every key and collect the key list."""
        for key in L.keys():
            if key.kind == "printed":
                parts = self.add_printed_key(key)
                cap = None
            else:
                parts = self.add_cap_key(key)
                cap = parts[0]
            self.key_list.append({"id": key.id, "cap": cap, "parts": parts, "travel": key.travel})

    def add_display(self):
        """Emit the display and its pocket in the face."""
        display = rounded_rect(*L.DISPLAY_CENTER, L.DISPLAY_WIDTH, L.DISPLAY_HEIGHT, 0.0)
        bottom = L.FACE_TOP_Z - L.DISPLAY_DEPTH
        self.emit(f"display = {prism(display, bottom, L.FACE_TOP_Z + L.DISPLAY_RISE)} | {material(L.DISPLAY)}")
        self.emit(f"_display_pocket = {prism(display, bottom, CUTTER_TOP_Z)}")
        self.face_cutters.append("_display_pocket")

    def add_shell(self):
        """Emit the upper body with its rounded top edge, and the region of the grip that splits it.

        The face and the grip are both cut from this one shell along the grip
        edge, so their tops meet flush at the edge, and the rounding runs along
        the body's outline only, never along the edge between them.
        """
        self.emit(
            f"_shell = {prism(L.body_outline(), L.FACE_BOTTOM_Z, L.FACE_TOP_Z)}"
            f" | bevel(top_rim,{number(L.FACE_EDGE_RADIUS)},segs={FACE_EDGE_SEGMENTS})"
        )
        self.emit(f"_grip_region = {prism(L.grip_region(), L.FACE_BOTTOM_Z - CUTTER_MARGIN, CUTTER_TOP_Z)}")

    def add_face(self):
        """Emit the glossy top face: the shell above the grip edge, with every hole, the display pocket and the printed
        labels cut out."""
        cutters = "".join(f" | cut({name})" for name in self.face_cutters)
        self.emit(f"face = _shell | cut(_grip_region){cutters} | smooth(angle={SMOOTH_ANGLE}) | {material(L.FACE)}")

    def add_body_and_grip(self):
        """Emit the gray lower body under the face and the grip at the bottom end.

        The grip is the shell below the grip edge, cut down by `_grip_top`: a
        cylinder around the x axis whose crest runs along the edge's lowest
        point and which falls GRIP_DROP to the bottom end, joined with a block
        that keeps everything above the crest at full height. Between the edge
        and the crest the grip is therefore level with the face.
        """
        self.emit(
            f"body = {prism(L.body_outline(), 0.0, L.FACE_BOTTOM_Z)}"
            f" | smooth(angle={SMOOTH_ANGLE}) | {material(L.GRIP)}"
        )
        run = L.GRIP_EDGE_Y + L.BODY_LENGTH / 2
        radius = (run * run + L.GRIP_DROP * L.GRIP_DROP) / (2 * L.GRIP_DROP)
        block_start_y = L.GRIP_EDGE_Y - GRIP_BLOCK_OVERLAP
        above_crest = [
            (-L.BODY_WIDTH, block_start_y),
            (L.BODY_WIDTH, block_start_y),
            (L.BODY_WIDTH, L.GRIP_EDGE_Y + L.BODY_LENGTH),
            (-L.BODY_WIDTH, L.GRIP_EDGE_Y + L.BODY_LENGTH),
        ]
        self.emit(
            f"_grip_top = cyl({number(radius)},{number(L.BODY_WIDTH * 2)},segs={GRIP_CYLINDER_SEGMENTS},axis=x)"
            f" | align(x,center,0) | align(y,center,{number(L.GRIP_EDGE_Y)})"
            f" | align(z,max,{number(L.FACE_TOP_Z + GRIP_CREST_RISE)})"
            f" | add({prism(above_crest, L.FACE_BOTTOM_Z - CUTTER_MARGIN, CUTTER_TOP_Z)})"
        )
        self.emit(
            f"grip = _shell | intersect(_grip_region) | intersect(_grip_top)"
            f" | smooth(angle={SMOOTH_ANGLE}) | {material(L.GRIP)}"
        )

    def build(self):
        """Emit the whole model in dependency order."""
        self.add_keys()
        self.add_display()
        self.add_shell()
        self.add_face()
        self.add_body_and_grip()


def main():
    """Write the model and the key list into the build directory given as the only argument."""
    build = Path(sys.argv[1])
    build.mkdir(parents=True, exist_ok=True)
    model = Model()
    model.build()
    (build / MODEL_FILE).write_text("\n".join(model.lines) + "\n")
    (build / KEY_LIST_FILE).write_text(json.dumps(model.key_list, indent=2) + "\n")


if __name__ == "__main__":
    main()
