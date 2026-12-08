"""Dimensions, materials and key layout of the Logitech Harmony Touch.

All lengths are millimeters. The origin is the center of the body outline. X
points to the right edge, Y points to the top end with the Off key, and Z
points up from the lowest part of the modeled body.

Logitech gives the remote as 56 mm wide and 186.5 mm long. The outline, the
key positions and the label positions come from a straight front view of the
Touch at about 10.7 pixels per millimeter, mirrored where the photo is a
fraction of a millimeter off center, because the remote itself is symmetric.
The display window is 36 x 49 mm, measured on the remote.

This file is the only source of the layout. `generate.py` turns it into the
Forma model and the key list that the render script reads.
"""

import math
from dataclasses import dataclass, field
from enum import Enum
from typing import NamedTuple

import glyphs
from shapes import MODEL_RESOLUTION, circle, mirrored_half, rounded_rect, turned_45

#: Body width at its widest point, from Logitech's specification.
BODY_WIDTH = 56.0
#: Body length from end to end, from Logitech's specification.
BODY_LENGTH = 186.5

#: The right half of the body outline seen from above, from the top end on the axis down the right edge to the bottom
#: end on the axis. Traced on the front view where the edge crosses the middle between the body and the background,
#: averaged with the mirrored left half.
BODY_HALF_OUTLINE = [
    (0.00, 93.25),
    (1.69, 93.25),
    (5.06, 93.04),
    (7.59, 92.79),
    (10.12, 92.44),
    (12.65, 91.92),
    (13.92, 91.56),
    (15.61, 90.98),
    (17.29, 90.21),
    (18.98, 89.22),
    (20.24, 88.27),
    (21.51, 87.06),
    (22.35, 86.05),
    (23.20, 84.82),
    (24.04, 83.24),
    (24.46, 82.29),
    (25.27, 79.96),
    (25.62, 78.56),
    (25.89, 77.16),
    (26.36, 73.34),
    (26.87, 65.23),
    (27.29, 55.53),
    (27.60, 43.59),
    (27.86, 28.02),
    (28.00, 5.46),
    (28.00, -4.24),
    (27.83, -25.78),
    (27.62, -36.32),
    (27.19, -50.31),
    (26.50, -64.48),
    (26.32, -67.47),
    (26.01, -70.73),
    (25.97, -72.04),
    (25.80, -73.71),
    (25.43, -76.05),
    (24.87, -78.66),
    (24.52, -79.87),
    (24.28, -80.66),
    (23.44, -82.69),
    (23.02, -83.54),
    (22.19, -84.97),
    (21.35, -86.12),
    (20.51, -87.07),
    (19.26, -88.20),
    (18.00, -89.12),
    (16.33, -90.10),
    (14.65, -90.85),
    (12.98, -91.43),
    (11.30, -91.90),
    (9.63, -92.30),
    (6.70, -92.78),
    (4.19, -93.06),
    (1.26, -93.25),
    (0.00, -93.25),
]

#: Height of the glossy black top face. The keys rise above it.
FACE_TOP_Z = 14.0
#: Lower edge of the top face part, where it sits on the gray body.
FACE_BOTTOM_Z = 6.0
#: Rounding of the edge of the top face, which shows as the glossy band around it.
FACE_EDGE_RADIUS = 2.6

#: The matte gray grip at the bottom end begins where the top face ends, on the curve y = GRIP_EDGE_Y +
#: GRIP_EDGE_CURVATURE * x^2. The edge is a flush seam: the face and the grip are one surface there, without a step or
#: a rounded edge. GRIP_EDGE_Y is the edge's y on the axis, -75.8 mm on the front view.
GRIP_EDGE_Y = -75.8
#: How fast the grip edge rises toward the sides, in 1/mm. On the front view the edge lies at -73.7 mm 18.6 mm out
#: from the axis, which gives (75.8 - 73.7) / 18.6^2.
GRIP_EDGE_CURVATURE = 0.00607
#: Segments that approximate the grip edge across `grip_region`, 112 mm wide. 64 keep every segment within 0.005 mm of
#: the curve.
GRIP_EDGE_SAMPLES = 64
#: The grip's top stays level with the face down to the edge's lowest point on the axis and from there falls toward
#: the bottom end along a circle around the x axis, GRIP_DROP lower at the bottom end.
GRIP_DROP = 6.0

#: Width of the display window, measured on the remote. The window is centered across the body.
DISPLAY_WIDTH = 36.0
#: Height of the display window, measured on the remote.
DISPLAY_HEIGHT = 49.0
#: Distance from the body's top end down to the top edge of the display window, from the front view.
DISPLAY_TOP_OFFSET = 47.0
#: Y of the display window's top edge.
DISPLAY_TOP_Y = BODY_LENGTH / 2 - DISPLAY_TOP_OFFSET
#: Center (x, y) of the display window.
DISPLAY_CENTER = (0.0, DISPLAY_TOP_Y - DISPLAY_HEIGHT / 2)
#: Depth of the display pocket in the top face.
DISPLAY_DEPTH = 1.0
#: The display surface lies this far above the top face, so it is the topmost surface of its area.
DISPLAY_RISE = 0.01

#: Height of the top of a regular key cap.
KEY_TOP_Z = 15.6
#: Height of the lowest point of a key cap, inside the body. A pressed cap goes KEY_TRAVEL down and still ends inside
#: the floor of its hole.
KEY_BOTTOM_Z = 13.6
#: Height of the floor of the key holes. It lies only 0.3 mm below the face, so the narrow gap around a cap catches
#: light and shows as a fine line as in the front view, not as a black trench.
KEY_HOLE_FLOOR_Z = 13.7
#: Rounding of the top edge of a key cap.
KEY_EDGE_RADIUS = 0.6
#: Gap between a key cap and the hole of the face around it.
KEY_CLEARANCE = 0.25
#: Distance a key moves down when pressed.
KEY_TRAVEL = 0.5

#: Stroke radius of printed labels. The strokes of the text on the front view measure 0.40 mm across.
INK_STROKE_RADIUS = 0.2
#: Factor by which a round stroke is flattened along z into a thin ink layer.
INK_FLATTENING = 0.25

#: Center (x, y) of the Off key at the top end.
OFF_CENTER = (-13.6, 76.2)
#: Width and height of the Off key, a stadium.
OFF_SIZE = (9.1, 2.8)
#: Height of the Off key's top, lower than the other keys.
OFF_TOP_Z = 15.0
#: Rounding of the Off key's top edge.
OFF_EDGE_RADIUS = 0.5
#: Width and height of rewind, fast forward, record and stop.
MEDIA_KEY_SIZE = (13.9, 5.0)
#: Distance of the media keys' centers from the axis; rewind and record sit left, fast forward and stop right.
MEDIA_KEY_X = 13.8
#: Y of the upper media row, rewind and fast forward.
MEDIA_UPPER_Y = 68.4
#: Y of the lower media row, record and stop.
MEDIA_LOWER_Y = 60.7
#: Corner radius of the media keys and of the play and pause key.
MEDIA_KEY_RADIUS = 1.4
#: Icon height of the double triangles of rewind and fast forward.
SKIP_ICON_SIZE = 2.0
#: Icon height of the dot of record and the square of stop.
RECORD_STOP_ICON_SIZE = 2.4
#: Center (x, y) of the tall play and pause key between the media rows.
PLAY_PAUSE_CENTER = (0.0, 64.3)
#: Width and height of the play and pause key.
PLAY_PAUSE_SIZE = (7.8, 12.0)
#: Y of the play icon, on the key's upper half.
PLAY_ICON_Y = 68.2
#: Y of the pause icon, on the key's lower half.
PAUSE_ICON_Y = 60.5
#: Icon height of play and pause.
PLAY_PAUSE_ICON_SIZE = 2.3
#: Height of the tops of the media keys and of the play and pause key at its ends.
MEDIA_TOP_Z = 15.8
#: The play and pause key is a rocker whose top dips toward its middle along its length: the middle lies this much
#: lower than the two ends.
PLAY_PAUSE_SAG = 0.3

#: Distance of favorite and home from the axis. Both are icons printed on the face above the display, each over a key
#: under the surface; favorite sits left, home right.
PRINTED_KEY_X = 11.2
#: Y of favorite and home.
PRINTED_KEY_Y = 50.0
#: Icon height of favorite and home.
PRINTED_ICON_SIZE = 3.1

#: Center (x, y) of the four way pad and of OK inside it.
DPAD_CENTER = (0.0, -32.25)
#: Side of the four way pad, a rounded square turned by 45 degrees. On the front view its flat sides lie 11.3 mm and
#: its tips 13.0 mm from the center, which gives the side and DPAD_CORNER_RADIUS.
DPAD_SIDE = 22.62
#: Corner radius of the four way pad.
DPAD_CORNER_RADIUS = 7.16
#: Height of the four way pad's top.
DPAD_TOP_Z = 15.9
#: Radius of OK.
OK_RADIUS = 5.05
#: Gap between OK and the hole of the four way pad around it.
OK_GAP = 0.4
#: Cap height of the OK label.
OK_LABEL_HEIGHT = 2.2
#: Directions of the four way pad's keys, in degrees counterclockwise from the positive x axis. Each key is the
#: quarter of the pad that faces its direction.
DPAD_RIGHT_DEG = 0
#: Direction of the up key.
DPAD_UP_DEG = 90
#: Direction of the left key.
DPAD_LEFT_DEG = 180
#: Direction of the down key.
DPAD_DOWN_DEG = 270
#: Half the angle a pad key spans around its direction, in degrees.
DPAD_WEDGE_HALF_ANGLE_DEG = 45
#: Gap between the four way pad and the keys around it, whose inner edges follow the pad.
DPAD_SURROUND_GAP = 2.3

#: Width and height of Exit and Menu above the pad and of mute and back below it.
WIDE_KEY_SIZE = (18.2, 5.4)
#: Distance of the wide keys' centers from the axis; Exit and mute sit left, Menu and back right.
WIDE_KEY_X = 11.7
#: Y of Exit and Menu.
EXIT_MENU_Y = -16.95
#: Y of mute and back.
MUTE_BACK_Y = -47.45
#: Corner radius of the wide keys.
WIDE_KEY_RADIUS = 1.6
#: Distance of the wide keys' labels from the axis.
WIDE_LABEL_X = 12.2
#: Y of the Exit and Menu labels.
EXIT_MENU_LABEL_Y = -16.8
#: Y of the mute and back icons.
MUTE_BACK_LABEL_Y = -47.4
#: Icon height of mute and back.
MUTE_BACK_ICON_SIZE = 2.2

#: Width and height of the volume and channel rockers beside the pad, each one cap with an up half and a down half.
ROCKER_SIZE = (10.0, 20.4)
#: Distance of the rockers' centers from the axis; volume sits left, channel right.
ROCKER_X = 15.75
#: Y of the rockers' centers.
ROCKER_Y = -32.2
#: Corner radius of the rockers.
ROCKER_RADIUS = 1.6
#: Distance of the Vol and Ch labels from the axis.
ROCKER_LABEL_X = 17.9
#: Y of the Vol and Ch labels.
ROCKER_LABEL_Y = -32.1
#: The rocker tops dip toward their middle along their length: the middle lies this much lower than the two ends.
ROCKER_SAG = 0.5

#: Y of the bar of DVR, Guide and Info, three keys with a narrow gap between them.
TRIO_Y = -56.9
#: Height of the bar.
TRIO_HEIGHT = 5.4
#: Distance of the bar's ends from the axis.
TRIO_OUTER_X = 20.75
#: Distance of the middle of each gap from the axis.
TRIO_INNER_X = 6.7
#: Width of each gap.
TRIO_GAP = 0.45
#: Corner radius at the bar's ends.
TRIO_OUTER_RADIUS = 2.2
#: Corner radius at the gaps.
TRIO_INNER_RADIUS = 0.5
#: Y of the labels.
TRIO_LABEL_Y = -56.75
#: X of the DVR, Guide and Info labels.
TRIO_LABEL_X = (-12.8, 0.0, 13.75)

#: Label cap height of the text keys.
TEXT_LABEL_HEIGHT = 2.15
#: Label cap height of the Off key.
OFF_LABEL_HEIGHT = 1.6

#: Width and height of the color keys, each with a colored bar centered on its cap.
COLOR_KEY_SIZE = (8.3, 3.5)
#: X of the red, green, yellow and blue keys.
COLOR_KEY_X = (-16.55, -5.5, 5.5, 16.55)
#: Y of the color keys.
COLOR_KEY_Y = -65.35
#: Corner radius of the color keys.
COLOR_KEY_RADIUS = 1.6
#: Length of the colored bar on each color key.
COLOR_BAR_LENGTH = 6.2
#: A rocker top sags by its sagitta s over its length L, which bends it into an arc of angle 8 * s / L. That follows
#: from s = L^2 / (8 R) for an arc of radius R, whose angle is L / R.
SAGITTA_ANGLE_FACTOR = 8


@dataclass(frozen=True)
class Material:
    """A surface material, with its color as an sRGB hex string as it appears in the front view.

    @property name: the material name, which the glTF export and Blender keep.
    @property color: the base color as `#rrggbb`.
    @property roughness: the surface roughness from 0 (mirror) to 1 (fully matte).
    @property metallic: 0 for plastic and ink, 1 for metal; every material of the Touch is 0.
    """

    name: str
    color: str
    roughness: float
    metallic: float = 0.0

    def rgb(self):
        """Return the color as sRGB fractions from 0 to 1; Forma converts them to linear values for glTF."""
        return tuple(int(self.color[index : index + 2], 16) / 255 for index in (1, 3, 5))


#: The glossy black top face.
FACE = Material("face", "#1e1d20", 0.08)
#: The matte gray grip and the body under the face.
GRIP = Material("grip", "#444346", 0.85)
#: The satin caps of the hard keys.
KEYCAP = Material("keycap", "#333235", 0.45)
#: The white ink of labels and icons.
INK = Material("ink", "#efeef1", 0.4)
#: The red ink of the record dot.
INK_RECORD = Material("ink_record", "#e5474c", 0.4)
#: The display surface, which the render cuts out.
DISPLAY = Material("display", "#000000", 0.5)
#: The bar of the red color key.
COLOR_RED = Material("color_red", "#e4474a", 0.4)
#: The bar of the green color key.
COLOR_GREEN = Material("color_green", "#60b654", 0.4)
#: The bar of the yellow color key.
COLOR_YELLOW = Material("color_yellow", "#f8dc30", 0.4)
#: The bar of the blue color key.
COLOR_BLUE = Material("color_blue", "#0491c5", 0.4)


class KeyKind(Enum):
    """How a key appears on the remote."""

    #: A key with its own cap, which moves when pressed.
    CAP = "cap"
    #: An icon printed on the face over a key under the surface; it has no cap and does not move.
    PRINTED = "printed"


class Dip(NamedTuple):
    """The arc a sagging cap top is bent into. Lengths are millimeters.

    @property center_y: y of the cap's middle, where the top is lowest.
    @property radius: radius of the arc.
    @property angle_deg: angle the arc spans, in degrees.
    @property depth: how far the middle lies below the ends.
    """

    center_y: float
    radius: float
    angle_deg: float
    depth: float


def body_outline():
    """Return the full body outline seen from above, counterclockwise."""
    return mirrored_half(BODY_HALF_OUTLINE)


def grip_edge_y(offset_x):
    """Return the y of the edge between the top face and the grip.

    @param offset_x: the x where the edge is wanted, in millimeters from the axis.
    @returns: the edge's y there, in millimeters.
    """
    return GRIP_EDGE_Y + GRIP_EDGE_CURVATURE * offset_x * offset_x


def grip_region():
    """Return the region below the grip edge, reaching past the body on both sides and past its bottom end.

    The body is split along this region into the glossy face above the edge
    and the grip below it, so both share the edge exactly. The region reaches
    a body width past each side and a body length below the center, so none
    of its sides lies on a face of the body.

    @returns: the counterclockwise outline: the bottom from left to right, then the grip edge from right to left.
    """
    reach_x, reach_y = BODY_WIDTH, BODY_LENGTH
    edge_xs = [reach_x - 2 * reach_x * index / GRIP_EDGE_SAMPLES for index in range(GRIP_EDGE_SAMPLES + 1)]
    return [(-reach_x, -reach_y), (reach_x, -reach_y)] + [(edge_x, grip_edge_y(edge_x)) for edge_x in edge_xs]


def dpad_outline(dilate=0.0, resolution=MODEL_RESOLUTION):
    """Return the four way pad outline grown by `dilate`, without its hole for OK.

    @param dilate: distance by which every edge moves outward.
    @param resolution: how finely the corners follow their arcs; MODEL_RESOLUTION, the default, is the model's.
    """
    return turned_45(
        rounded_rect(*DPAD_CENTER, DPAD_SIDE, DPAD_SIDE, DPAD_CORNER_RADIUS, dilate, resolution), DPAD_CENTER
    )


@dataclass
class Shape:
    """Outline of a key cap seen from above.

    @property outline: function of `dilate` that returns the outer outline grown by that distance, so the same shape
        gives the hole the key needs in the face. Every outline function takes a `shapes.Resolution` as its last,
        optional argument, MODEL_RESOLUTION by default.
    @property hole: None, or a function that returns an outline cut out of the cap after rounding, such as the hole
        of the four way pad that OK sits in.
    @property notch: None, or a function of `dilate` that returns an outline cut out of the cap and, shrunk by
        `dilate`, out of its hole in the face. Keys around the four way pad use it to follow the pad's edge.
    @property sag: how much lower the middle of the cap top lies than its two ends along y, in millimeters. 0, the
        default, gives a flat top; a rocker has a positive sag, and its top follows a circular arc along y.
    """

    outline: object
    hole: object = None
    notch: object = None
    sag: float = 0.0

    def dip(self):
        """Return the arc of a sagging top, or None for a flat top.

        The top is the cap's length L bent into an arc of angle
        SAGITTA_ANGLE_FACTOR * sag / L around the cap's middle. The ends then
        rise above the middle by the arc's true depth, which is within 0.2
        percent of the sag for every sag of this layout.

        @returns: the `Dip`, or None when the sag is 0.
        """
        if not self.sag:
            return None
        outline_ys = [point_y for _, point_y in self.outline(0.0)]
        length = max(outline_ys) - min(outline_ys)
        angle = SAGITTA_ANGLE_FACTOR * self.sag / length
        radius = length / angle
        return Dip(
            (max(outline_ys) + min(outline_ys)) / 2, radius, math.degrees(angle), radius * (1 - math.cos(angle / 2))
        )

    def top_offset(self, at_y):
        """Return how far the cap top lies below the top of its ends.

        @param at_y: the y where the offset is wanted, in millimeters.
        @returns: the offset in millimeters: the true depth in the middle, 0 at the ends, and 0 everywhere for a flat
            top.
        """
        dip = self.dip()
        if dip is None:
            return 0.0
        return dip.depth - dip.radius * (1 - math.cos((at_y - dip.center_y) / dip.radius))


@dataclass
class Key:
    """One pressable element of the Touch, rendered and outlined on its own.

    @property id: names the key in `buttons.json` and in the layer file names.
    @property name: the `ButtonKey` the remote's configuration names the key by, such as `VolumeMute`. The names are
        the key codes the Touch's firmware 4.15.330 uses in its own key test, which lays out the same keys.
    @property shape: the cap outline, or None for a printed key.
    @property material: the cap material; KEYCAP for every hard key.
    @property labels: pairs of a glyph component in model coordinates and the material it is printed in.
    @property top_z: height of the cap top, where the labels are printed; FACE_TOP_Z for a printed key.
    @property bottom_z: lowest point of the cap inside the face.
    @property edge_radius: rounding of the cap's top edge.
    @property clip: None, or an outline that cuts this key out of a cap shared with other keys, such as one direction
        of the four way pad or one half of a rocker.
    @property travel: distance the key moves down when pressed; 0 for a printed key, which does not move.
    @property kind: the `KeyKind`; `KeyKind.CAP`, the default, for a key with its own cap.
    """

    id: str
    shape: object
    name: str = field(kw_only=True)
    material: Material = KEYCAP
    labels: list = field(default_factory=list)
    top_z: float = KEY_TOP_Z
    bottom_z: float = KEY_BOTTOM_Z
    edge_radius: float = KEY_EDGE_RADIUS
    clip: object = None
    travel: float = KEY_TRAVEL
    kind: KeyKind = KeyKind.CAP


def labeled(components, material=INK):
    """Pair every glyph component with the material it is printed in.

    @param components: glyph components in model coordinates.
    @param material: the ink; INK, the default, is white.
    @returns: a list of (component, material) pairs, the form `Key.labels` takes.
    """
    return [(component, material) for component in components]


def rect_shape(center, size, radius, notch=None, sag=0.0):
    """Return the shape of a key with a rounded rectangular cap.

    @param center: (x, y) of the cap's center.
    @param size: (width, height) of the cap.
    @param radius: corner radius, one value or four as `rounded_rect` takes them.
    @param notch: None, the default, or a function of `dilate` as `Shape.notch` takes it.
    @param sag: how far the top's middle lies below its ends; 0, the default, gives a flat top.
    @returns: the `Shape`.
    """
    return Shape(
        lambda dilate, resolution=MODEL_RESOLUTION: rounded_rect(
            center[0], center[1], size[0], size[1], radius, dilate, resolution
        ),
        notch=notch,
        sag=sag,
    )


def pad_notch(dilate, resolution=MODEL_RESOLUTION):
    """Return the area that keys around the four way pad leave free.

    @param dilate: the distance by which the notch shrinks, so a hole in the face, grown by the key clearance, follows
        the pad as closely as the cap does.
    @param resolution: how finely the corners follow their arcs; MODEL_RESOLUTION, the default, is the model's.
    @returns: the pad outline grown by DPAD_SURROUND_GAP less `dilate`.
    """
    return dpad_outline(DPAD_SURROUND_GAP - dilate, resolution)


def half_clip(center, size, upper):
    """Return a rectangle that selects one half of a cap, split at its middle.

    @param center: (x, y) of the cap's center.
    @param size: (width, height) of the cap.
    @param upper: True for the upper half, False for the lower.
    @returns: the rectangle as four corners. It reaches twice the cap's size past the middle, so it covers the half
        with room to spare.
    """
    cx, cy = center
    width, height = size[0] * 2, size[1] * 2
    if upper:
        return [(cx - width, cy), (cx + width, cy), (cx + width, cy + height), (cx - width, cy + height)]
    return [(cx - width, cy - height), (cx + width, cy - height), (cx + width, cy), (cx - width, cy)]


def dpad_wedge(direction_deg):
    """Return a triangle from the pad center that selects the quarter of the pad facing a direction.

    @param direction_deg: the direction in degrees counterclockwise from the positive x axis, one of the `DPAD_*_DEG`.
    @returns: the triangle's three corners. Its far corners lie twice the pad's side away, beyond the pad.
    """
    reach = DPAD_SIDE * 2
    cx, cy = DPAD_CENTER
    points = [(cx, cy)]
    for offset in (-DPAD_WEDGE_HALF_ANGLE_DEG, DPAD_WEDGE_HALF_ANGLE_DEG):
        angle = math.radians(direction_deg + offset)
        points.append((cx + reach * math.cos(angle), cy + reach * math.sin(angle)))
    return points


def media_keys():
    """Return Off and the media keys at the top end."""
    icon = glyphs.icon
    result = [
        Key(
            "off",
            Shape(
                lambda dilate, resolution=MODEL_RESOLUTION: rounded_rect(
                    *OFF_CENTER, *OFF_SIZE, OFF_SIZE[1] / 2, dilate, resolution
                )
            ),
            name="PowerOffActivity",
            labels=labeled(glyphs.text("Off", OFF_LABEL_HEIGHT, OFF_CENTER)),
            top_z=OFF_TOP_Z,
            edge_radius=OFF_EDGE_RADIUS,
        )
    ]
    for key_id, name, side, row_y, size, ink in (
        ("rewind", "Rewind", -1, MEDIA_UPPER_Y, SKIP_ICON_SIZE, INK),
        ("fastForward", "FastForward", 1, MEDIA_UPPER_Y, SKIP_ICON_SIZE, INK),
        ("record", "Record", -1, MEDIA_LOWER_Y, RECORD_STOP_ICON_SIZE, INK_RECORD),
        ("stop", "Stop", 1, MEDIA_LOWER_Y, RECORD_STOP_ICON_SIZE, INK),
    ):
        center = (side * MEDIA_KEY_X, row_y)
        result.append(
            Key(
                key_id,
                rect_shape(center, MEDIA_KEY_SIZE, MEDIA_KEY_RADIUS),
                name=name,
                labels=labeled(icon(key_id, size, center), ink),
                top_z=MEDIA_TOP_Z,
            )
        )
    play_pause = rect_shape(PLAY_PAUSE_CENTER, PLAY_PAUSE_SIZE, MEDIA_KEY_RADIUS, sag=PLAY_PAUSE_SAG)
    for key_id, name, upper, icon_y in (("play", "Play", True, PLAY_ICON_Y), ("pause", "Pause", False, PAUSE_ICON_Y)):
        result.append(
            Key(
                key_id,
                play_pause,
                name=name,
                labels=labeled(icon(key_id, PLAY_PAUSE_ICON_SIZE, (0.0, icon_y))),
                top_z=MEDIA_TOP_Z,
                clip=half_clip(PLAY_PAUSE_CENTER, PLAY_PAUSE_SIZE, upper),
            )
        )
    return result


def printed_keys():
    """Return favorite and home, printed on the face above the display."""
    return [
        Key(
            key_id,
            None,
            name=name,
            labels=labeled(glyphs.icon(key_id, PRINTED_ICON_SIZE, (side * PRINTED_KEY_X, PRINTED_KEY_Y))),
            top_z=FACE_TOP_Z,
            travel=0.0,
            kind=KeyKind.PRINTED,
        )
        for key_id, name, side in (("favorite", "Favorites", -1), ("home", "Home", 1))
    ]


def pad_keys():
    """Return Exit, Menu, the rockers, the four way pad, OK, mute and back."""
    text = glyphs.text
    result = []
    for key_id, label, side, row_y, label_y in (
        ("exit", "Exit", -1, EXIT_MENU_Y, EXIT_MENU_LABEL_Y),
        ("menu", "Menu", 1, EXIT_MENU_Y, EXIT_MENU_LABEL_Y),
    ):
        result.append(
            Key(
                key_id,
                rect_shape((side * WIDE_KEY_X, row_y), WIDE_KEY_SIZE, WIDE_KEY_RADIUS, pad_notch),
                name=label,
                labels=labeled(text(label, TEXT_LABEL_HEIGHT, (side * WIDE_LABEL_X, label_y))),
            )
        )
    for prefix, name_prefix, label, side in (("volume", "Volume", "Vol", -1), ("channel", "Channel", "Ch", 1)):
        center = (side * ROCKER_X, ROCKER_Y)
        rocker = rect_shape(center, ROCKER_SIZE, ROCKER_RADIUS, pad_notch, sag=ROCKER_SAG)
        label_parts = labeled(text(label, TEXT_LABEL_HEIGHT, (side * ROCKER_LABEL_X, ROCKER_LABEL_Y)))
        # The label sits across the middle of the rocker, so each half carries the part of it that the half covers;
        # the generator clips the label with the key.
        for suffix, upper in (("Up", True), ("Down", False)):
            result.append(
                Key(
                    prefix + suffix,
                    rocker,
                    name=name_prefix + suffix,
                    labels=label_parts,
                    clip=half_clip(center, ROCKER_SIZE, upper),
                )
            )
    pad = Shape(
        dpad_outline,
        hole=lambda resolution=MODEL_RESOLUTION: circle(*DPAD_CENTER, OK_RADIUS + OK_GAP, resolution=resolution),
    )
    for key_id, name, direction in (
        ("up", "DirectionUp", DPAD_UP_DEG),
        ("left", "DirectionLeft", DPAD_LEFT_DEG),
        ("right", "DirectionRight", DPAD_RIGHT_DEG),
        ("down", "DirectionDown", DPAD_DOWN_DEG),
    ):
        result.append(Key(key_id, pad, name=name, top_z=DPAD_TOP_Z, clip=dpad_wedge(direction)))
    result.append(
        Key(
            "ok",
            Shape(lambda dilate, resolution=MODEL_RESOLUTION: circle(*DPAD_CENTER, OK_RADIUS, dilate, resolution)),
            name="Select",
            labels=labeled(text("OK", OK_LABEL_HEIGHT, DPAD_CENTER)),
        )
    )
    for key_id, name, side in (("mute", "VolumeMute", -1), ("back", "PrevChannel", 1)):
        result.append(
            Key(
                key_id,
                rect_shape((side * WIDE_KEY_X, MUTE_BACK_Y), WIDE_KEY_SIZE, WIDE_KEY_RADIUS, pad_notch),
                name=name,
                labels=labeled(glyphs.icon(key_id, MUTE_BACK_ICON_SIZE, (side * WIDE_LABEL_X, MUTE_BACK_LABEL_Y))),
            )
        )
    return result


def trio_shape(left, right, outer_side):
    """Return the shape of one key of the DVR, Guide and Info bar between `left` and `right`.

    @param left: x of the left edge.
    @param right: x of the right edge.
    @param outer_side: -1 for the left key, whose left corners are the bar's rounded ends, 1 for the right key, 0 for
        the middle key.
    @returns: the shape, a rectangle with TRIO_OUTER_RADIUS at the bar's ends and TRIO_INNER_RADIUS at the gaps.
    """
    outer, inner = TRIO_OUTER_RADIUS, TRIO_INNER_RADIUS
    # Corner order of `rounded_rect`: top right, top left, bottom left, bottom right.
    radii = {-1: (inner, outer, outer, inner), 0: (inner,) * 4, 1: (outer, inner, inner, outer)}[outer_side]
    return Shape(
        lambda dilate, resolution=MODEL_RESOLUTION: rounded_rect(
            (left + right) / 2, TRIO_Y, right - left, TRIO_HEIGHT, radii, dilate, resolution
        )
    )


def lower_keys():
    """Return DVR, Guide, Info and the four color keys."""
    result = []
    spans = (
        (-TRIO_OUTER_X, -TRIO_INNER_X - TRIO_GAP / 2),
        (-TRIO_INNER_X + TRIO_GAP / 2, TRIO_INNER_X - TRIO_GAP / 2),
        (TRIO_INNER_X + TRIO_GAP / 2, TRIO_OUTER_X),
    )
    for (left, right), key_id, label, outer_side, label_x in zip(
        spans, ("dvr", "guide", "info"), ("DVR", "Guide", "Info"), (-1, 0, 1), TRIO_LABEL_X, strict=True
    ):
        result.append(
            Key(
                key_id,
                trio_shape(left, right, outer_side),
                name=label,
                labels=labeled(glyphs.text(label, TEXT_LABEL_HEIGHT, (label_x, TRIO_LABEL_Y))),
            )
        )
    for key_id, name, key_x, color in zip(
        ("red", "green", "yellow", "blue"),
        ("Red", "Green", "Yellow", "Blue"),
        COLOR_KEY_X,
        (COLOR_RED, COLOR_GREEN, COLOR_YELLOW, COLOR_BLUE),
        strict=True,
    ):
        bar = glyphs.icon("bar", COLOR_BAR_LENGTH, (key_x, COLOR_KEY_Y))
        result.append(
            Key(
                key_id,
                rect_shape((key_x, COLOR_KEY_Y), COLOR_KEY_SIZE, COLOR_KEY_RADIUS),
                name=name,
                labels=labeled(bar, color),
            )
        )
    return result


def keys():
    """Return every key of the Touch, from the top end down."""
    return media_keys() + printed_keys() + pad_keys() + lower_keys()
