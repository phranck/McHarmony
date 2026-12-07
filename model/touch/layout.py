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

import glyphs
from shapes import circle, mirrored_half, rounded_rect, turned_45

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
#: GRIP_EDGE_CURVATURE * x^2. On the front view the edge lies at y = -75.8 on the axis and at -73.7 mm, 18.6 mm out.
#: The edge is a flush seam: the face and the grip are one surface there, without a step or a rounded edge.
GRIP_EDGE_Y = -75.8
GRIP_EDGE_CURVATURE = 0.00607
#: Segments that approximate the grip edge across `grip_region`, 112 mm wide. 64 keep every segment within 0.005 mm of
#: the curve.
GRIP_EDGE_SAMPLES = 64
#: The grip's top stays level with the face down to the edge's lowest point on the axis and from there falls toward
#: the bottom end along a circle around the x axis, GRIP_DROP lower at the bottom end.
GRIP_DROP = 6.0

#: The display window: measured 36 x 49 mm, centered across the body, its top edge 47.0 mm below the top end.
DISPLAY_WIDTH = 36.0
DISPLAY_HEIGHT = 49.0
DISPLAY_TOP_Y = BODY_LENGTH / 2 - 47.0
DISPLAY_CENTER = (0.0, DISPLAY_TOP_Y - DISPLAY_HEIGHT / 2)
#: Depth of the display pocket in the top face.
DISPLAY_DEPTH = 1.0
#: The display surface lies this far above the top face, so it is the topmost surface of its area.
DISPLAY_RISE = 0.01

#: Top of a regular key cap above the face, the lowest point of a cap inside the body, and the floor of the key holes.
#: The floor lies only 0.3 mm below the face, so the narrow gap around a cap catches light and shows as a fine line
#: as in the front view, not as a black trench. A pressed cap goes KEY_TRAVEL down and still ends inside the floor.
KEY_TOP_Z = 15.6
KEY_BOTTOM_Z = 13.6
KEY_HOLE_FLOOR_Z = 13.7
#: Rounding of the top edge of a key cap.
KEY_EDGE_RADIUS = 0.6
#: Gap between a key cap and the hole of the face around it.
KEY_CLEARANCE = 0.25
#: Distance a key moves down when pressed.
KEY_TRAVEL = 0.5

#: Stroke radius of printed labels, and how far a stroke is flattened into an ink layer. The strokes of the text on the
#: front view measure 0.40 mm across.
INK_STROKE_RADIUS = 0.2
INK_FLATTENING = 0.25

#: Media keys at the top: Off, rewind, play and pause, fast forward, record and stop.
OFF_CENTER = (-13.6, 76.2)
OFF_SIZE = (9.1, 2.8)
OFF_TOP_Z = 15.0
OFF_EDGE_RADIUS = 0.5
MEDIA_KEY_SIZE = (13.9, 5.0)
MEDIA_KEY_X = 13.8
MEDIA_UPPER_Y = 68.4
MEDIA_LOWER_Y = 60.7
MEDIA_KEY_RADIUS = 1.4
#: Icon heights: the double triangles of rewind and fast forward, and the dot of record and the square of stop.
SKIP_ICON_SIZE = 2.0
RECORD_STOP_ICON_SIZE = 2.4
PLAY_PAUSE_CENTER = (0.0, 64.3)
PLAY_PAUSE_SIZE = (7.8, 12.0)
PLAY_ICON_Y = 68.2
PAUSE_ICON_Y = 60.5
PLAY_PAUSE_ICON_SIZE = 2.3
MEDIA_TOP_Z = 15.8
#: The play and pause key is a rocker whose top dips toward its middle along its length: the middle lies this much
#: lower than the two ends.
PLAY_PAUSE_SAG = 0.3

#: Favorite and home: icons printed on the face above the display, each over a key under the surface.
PRINTED_KEY_X = 11.2
PRINTED_KEY_Y = 50.0
PRINTED_ICON_SIZE = 3.1

#: Four way pad around OK: a rounded square turned by 45 degrees. On the front view its flat sides lie 11.3 mm and its
#: tips 13.0 mm from the center, which gives the side and the corner radius.
DPAD_CENTER = (0.0, -32.25)
DPAD_SIDE = 22.62
DPAD_CORNER_RADIUS = 7.16
DPAD_TOP_Z = 15.9
OK_RADIUS = 5.05
OK_GAP = 0.4
OK_LABEL_HEIGHT = 2.2
#: Gap between the four way pad and the keys around it, whose inner edges follow the pad.
DPAD_SURROUND_GAP = 2.3

#: Exit and Menu above the pad, mute and back below it.
WIDE_KEY_SIZE = (18.2, 5.4)
WIDE_KEY_X = 11.7
EXIT_MENU_Y = -16.95
MUTE_BACK_Y = -47.45
WIDE_KEY_RADIUS = 1.6
WIDE_LABEL_X = 12.2
EXIT_MENU_LABEL_Y = -16.8
MUTE_BACK_LABEL_Y = -47.4
MUTE_BACK_ICON_SIZE = 2.2

#: Volume and channel rockers beside the pad, each one cap with an up half and a down half.
ROCKER_SIZE = (10.0, 20.4)
ROCKER_X = 15.75
ROCKER_Y = -32.2
ROCKER_RADIUS = 1.6
ROCKER_LABEL_X = 17.9
ROCKER_LABEL_Y = -32.1
#: The rocker tops dip toward their middle along their length: the middle lies this much lower than the two ends.
ROCKER_SAG = 0.5

#: DVR, Guide and Info: one bar of three keys with a narrow gap between them.
TRIO_Y = -56.9
TRIO_HEIGHT = 5.4
TRIO_OUTER_X = 20.75
TRIO_INNER_X = 6.7
TRIO_GAP = 0.45
TRIO_OUTER_RADIUS = 2.2
TRIO_INNER_RADIUS = 0.5
TRIO_LABEL_Y = -56.75
TRIO_LABEL_X = (-12.8, 0.0, 13.75)

#: Label cap height of the text keys.
TEXT_LABEL_HEIGHT = 2.15
OFF_LABEL_HEIGHT = 1.6

#: Color keys, each with a colored bar centered on its cap.
COLOR_KEY_SIZE = (8.3, 3.5)
COLOR_KEY_X = (-16.55, -5.5, 5.5, 16.55)
COLOR_KEY_Y = -65.35
COLOR_KEY_RADIUS = 1.6
COLOR_BAR_LENGTH = 6.2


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


FACE = Material("face", "#1e1d20", 0.08)
GRIP = Material("grip", "#444346", 0.85)
KEYCAP = Material("keycap", "#333235", 0.45)
INK = Material("ink", "#efeef1", 0.4)
INK_RECORD = Material("ink_record", "#e5474c", 0.4)
DISPLAY = Material("display", "#000000", 0.5)
COLOR_RED = Material("color_red", "#e4474a", 0.4)
COLOR_GREEN = Material("color_green", "#60b654", 0.4)
COLOR_YELLOW = Material("color_yellow", "#f8dc30", 0.4)
COLOR_BLUE = Material("color_blue", "#0491c5", 0.4)


def body_outline():
    """Return the full body outline seen from above, counterclockwise."""
    return mirrored_half(BODY_HALF_OUTLINE)


def grip_edge_y(x):
    """Return the y of the edge between the top face and the grip at `x`."""
    return GRIP_EDGE_Y + GRIP_EDGE_CURVATURE * x * x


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
    return [(-reach_x, -reach_y), (reach_x, -reach_y)] + [(x, grip_edge_y(x)) for x in edge_xs]


def dpad_outline(dilate=0.0):
    """Return the four way pad outline grown by `dilate`, without its hole for OK."""
    return turned_45(rounded_rect(*DPAD_CENTER, DPAD_SIDE, DPAD_SIDE, DPAD_CORNER_RADIUS, dilate), DPAD_CENTER)


@dataclass
class Shape:
    """Outline of a key cap seen from above.

    @property outline: function of `dilate` that returns the outer outline grown by that distance, so the same shape
        gives the hole the key needs in the face.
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

        The top is the cap's length L bent into an arc of angle 8 * sag / L
        around the cap's middle. The ends then rise above the middle by the
        arc's true depth, which is within 0.2 percent of the sag for every sag
        of this layout.

        @returns: (center y, radius, bend angle in degrees, true depth), lengths in millimeters.
        """
        if not self.sag:
            return None
        ys = [y for _, y in self.outline(0.0)]
        length = max(ys) - min(ys)
        angle = 8 * self.sag / length
        radius = length / angle
        return (max(ys) + min(ys)) / 2, radius, math.degrees(angle), radius * (1 - math.cos(angle / 2))

    def top_offset(self, y):
        """Return how far the cap top at `y` lies below the top of its ends: the true depth in the middle, 0 at the
        ends, and 0 everywhere for a flat top."""
        dip = self.dip()
        if dip is None:
            return 0.0
        center_y, radius, _angle, depth = dip
        return depth - radius * (1 - math.cos((y - center_y) / radius))


@dataclass
class Key:
    """One pressable element of the Touch, rendered and outlined on its own.

    @property id: names the key in `buttons.json` and in the layer file names.
    @property shape: the cap outline, or None for a printed key.
    @property material: the cap material; KEYCAP for every hard key.
    @property labels: pairs of a glyph component in model coordinates and the material it is printed in.
    @property top_z: height of the cap top, where the labels are printed; FACE_TOP_Z for a printed key.
    @property bottom_z: lowest point of the cap inside the face.
    @property edge_radius: rounding of the cap's top edge.
    @property clip: None, or an outline that cuts this key out of a cap shared with other keys, such as one direction
        of the four way pad or one half of a rocker.
    @property travel: distance the key moves down when pressed; 0 for a printed key, which does not move.
    @property kind: "cap" for a key with its own cap, "printed" for an icon printed on the face over a key under it.
    """

    id: str
    shape: object
    material: Material = KEYCAP
    labels: list = field(default_factory=list)
    top_z: float = KEY_TOP_Z
    bottom_z: float = KEY_BOTTOM_Z
    edge_radius: float = KEY_EDGE_RADIUS
    clip: object = None
    travel: float = KEY_TRAVEL
    kind: str = "cap"


def labeled(components, material=INK):
    """Pair every glyph component with the material it is printed in."""
    return [(component, material) for component in components]


def rect_shape(center, size, radius, notch=None, sag=0.0):
    """Return the shape of a key with a rounded rectangular cap, optionally notched by the four way pad and with a top
    that sags by `sag` toward its middle."""
    return Shape(
        lambda dilate: rounded_rect(center[0], center[1], size[0], size[1], radius, dilate), notch=notch, sag=sag
    )


def pad_notch(dilate):
    """Return the area that keys around the four way pad leave free: the pad grown by the gap, less `dilate`."""
    return dpad_outline(DPAD_SURROUND_GAP - dilate)


def half_clip(center, size, upper):
    """Return a rectangle that selects the upper or lower half of a cap of the given size, split at its middle."""
    cx, cy = center
    width, height = size[0] * 2, size[1] * 2
    if upper:
        return [(cx - width, cy), (cx + width, cy), (cx + width, cy + height), (cx - width, cy + height)]
    return [(cx - width, cy - height), (cx + width, cy - height), (cx + width, cy), (cx - width, cy)]


def dpad_wedge(direction_deg):
    """Return a triangle from the pad center that selects the quarter of the pad facing `direction_deg`."""
    reach = DPAD_SIDE * 2
    cx, cy = DPAD_CENTER
    points = [(cx, cy)]
    for offset in (-45, 45):
        angle = math.radians(direction_deg + offset)
        points.append((cx + reach * math.cos(angle), cy + reach * math.sin(angle)))
    return points


def media_keys():
    """Return Off and the media keys at the top end."""
    icon = glyphs.icon
    result = [
        Key(
            "off",
            Shape(lambda dilate: rounded_rect(*OFF_CENTER, *OFF_SIZE, OFF_SIZE[1] / 2, dilate)),
            labels=labeled(glyphs.text("Off", OFF_LABEL_HEIGHT, OFF_CENTER)),
            top_z=OFF_TOP_Z,
            edge_radius=OFF_EDGE_RADIUS,
        )
    ]
    for key_id, side, row_y, size, ink in (
        ("rewind", -1, MEDIA_UPPER_Y, SKIP_ICON_SIZE, INK),
        ("fastForward", 1, MEDIA_UPPER_Y, SKIP_ICON_SIZE, INK),
        ("record", -1, MEDIA_LOWER_Y, RECORD_STOP_ICON_SIZE, INK_RECORD),
        ("stop", 1, MEDIA_LOWER_Y, RECORD_STOP_ICON_SIZE, INK),
    ):
        center = (side * MEDIA_KEY_X, row_y)
        result.append(
            Key(
                key_id,
                rect_shape(center, MEDIA_KEY_SIZE, MEDIA_KEY_RADIUS),
                labels=labeled(icon(key_id, size, center), ink),
                top_z=MEDIA_TOP_Z,
            )
        )
    play_pause = rect_shape(PLAY_PAUSE_CENTER, PLAY_PAUSE_SIZE, MEDIA_KEY_RADIUS, sag=PLAY_PAUSE_SAG)
    for key_id, upper, icon_y in (("play", True, PLAY_ICON_Y), ("pause", False, PAUSE_ICON_Y)):
        result.append(
            Key(
                key_id,
                play_pause,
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
            labels=labeled(glyphs.icon(key_id, PRINTED_ICON_SIZE, (side * PRINTED_KEY_X, PRINTED_KEY_Y))),
            top_z=FACE_TOP_Z,
            travel=0.0,
            kind="printed",
        )
        for key_id, side in (("favorite", -1), ("home", 1))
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
                labels=labeled(text(label, TEXT_LABEL_HEIGHT, (side * WIDE_LABEL_X, label_y))),
            )
        )
    for prefix, label, side in (("volume", "Vol", -1), ("channel", "Ch", 1)):
        center = (side * ROCKER_X, ROCKER_Y)
        rocker = rect_shape(center, ROCKER_SIZE, ROCKER_RADIUS, pad_notch, sag=ROCKER_SAG)
        label_parts = labeled(text(label, TEXT_LABEL_HEIGHT, (side * ROCKER_LABEL_X, ROCKER_LABEL_Y)))
        # The label sits across the middle of the rocker, so each half carries the part of it that the half covers;
        # the generator clips the label with the key.
        for suffix, upper in (("Up", True), ("Down", False)):
            result.append(Key(prefix + suffix, rocker, labels=label_parts, clip=half_clip(center, ROCKER_SIZE, upper)))
    pad = Shape(dpad_outline, hole=lambda: circle(*DPAD_CENTER, OK_RADIUS + OK_GAP))
    for key_id, direction in (("up", 90), ("left", 180), ("right", 0), ("down", 270)):
        result.append(Key(key_id, pad, top_z=DPAD_TOP_Z, clip=dpad_wedge(direction)))
    result.append(
        Key(
            "ok",
            Shape(lambda dilate: circle(*DPAD_CENTER, OK_RADIUS, dilate)),
            labels=labeled(text("OK", OK_LABEL_HEIGHT, DPAD_CENTER)),
        )
    )
    for key_id, side in (("mute", -1), ("back", 1)):
        result.append(
            Key(
                key_id,
                rect_shape((side * WIDE_KEY_X, MUTE_BACK_Y), WIDE_KEY_SIZE, WIDE_KEY_RADIUS, pad_notch),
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
    return Shape(lambda dilate: rounded_rect((left + right) / 2, TRIO_Y, right - left, TRIO_HEIGHT, radii, dilate))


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
                labels=labeled(glyphs.text(label, TEXT_LABEL_HEIGHT, (label_x, TRIO_LABEL_Y))),
            )
        )
    for key_id, x, color in zip(
        ("red", "green", "yellow", "blue"), COLOR_KEY_X, (COLOR_RED, COLOR_GREEN, COLOR_YELLOW, COLOR_BLUE), strict=True
    ):
        bar = glyphs.icon("bar", COLOR_BAR_LENGTH, (x, COLOR_KEY_Y))
        result.append(
            Key(key_id, rect_shape((x, COLOR_KEY_Y), COLOR_KEY_SIZE, COLOR_KEY_RADIUS), labels=labeled(bar, color))
        )
    return result


def keys():
    """Return every key of the Touch, from the top end down."""
    return media_keys() + printed_keys() + pad_keys() + lower_keys()
