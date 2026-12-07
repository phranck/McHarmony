"""Letters and icons printed on the keys of the Touch model.

A glyph is a list of components. A component is either `Strokes`, lines of
round ink that touch each other and become one connected solid, or `Fill`, a
flat ink area inside a polygon. A stroke is a list of (x, y) points, and a
stroke with one point is a dot.

Letters are drawn in a box whose cap height is 1, with the baseline at 0.
Icons are drawn in a box of height 1 centered on the origin. `text` and `icon`
scale and move them into model coordinates in millimeters.
"""

import math
from dataclasses import dataclass

#: Straight segments that approximate a full circle in a stroke. 48 keeps a 2 mm letter bowl within 0.005 mm of the
#: true curve.
FULL_CIRCLE_SEGMENTS = 48

#: Smallest number of segments of any arc, so even a short arc bends.
MIN_ARC_SEGMENTS = 2

#: Gap between two letters, in cap heights.
LETTER_SPACING = 0.15

#: Height of lowercase letters such as e, n and u, in cap heights.
X_HEIGHT = 0.72

#: Height of the dot of an i, in cap heights.
DOT_HEIGHT = 0.96

#: Vertical radius of the round part of an n, h or u, in cap heights. The round part meets the stems this far below
#: the x height (n, h) or above the baseline (u).
ARCH_RADIUS_Y = 0.3


@dataclass(frozen=True)
class Strokes:
    """Ink lines of one connected piece of a glyph.

    @property strokes: list of strokes, each a list of (x, y) points; every stroke touches another one of the same
        component, so the model can join them into one solid.
    """

    strokes: list


@dataclass(frozen=True)
class Fill:
    """A flat ink area of a glyph.

    @property outline: the simple polygon that bounds the area, as a list of (x, y) points in either order.
    """

    outline: list


def arc(cx, cy, rx, ry, start_deg, end_deg):
    """Return points on an elliptic arc.

    @param cx: x of the center.
    @param cy: y of the center.
    @param rx: horizontal radius.
    @param ry: vertical radius.
    @param start_deg: angle of the first point, counterclockwise from the positive x axis.
    @param end_deg: angle of the last point. The arc runs counterclockwise when it is larger than `start_deg` and
        clockwise when it is smaller.
    @returns: the points from start to end, both included.
    """
    sweep = end_deg - start_deg
    count = max(MIN_ARC_SEGMENTS, round(abs(sweep) / 360 * FULL_CIRCLE_SEGMENTS))
    return [
        (
            cx + rx * math.cos(math.radians(start_deg + sweep * index / count)),
            cy + ry * math.sin(math.radians(start_deg + sweep * index / count)),
        )
        for index in range(count + 1)
    ]


def ellipse(cx, cy, rx, ry):
    """Return a closed elliptic stroke that starts and ends at its top.

    @param cx: x of the center.
    @param cy: y of the center.
    @param rx: horizontal radius.
    @param ry: vertical radius.
    @returns: the points of the stroke, with the first point repeated at the end.
    """
    return arc(cx, cy, rx, ry, 90, 450)


def _arch(left_x, right_x, base_y, top_y):
    """Return the arch of an n or h: up from `base_y` at the left stem, over the top, down to `base_y` at the right.

    @param left_x: x of the left stem.
    @param right_x: x of the right stem.
    @param base_y: height where the arch leaves the left stem and where its right leg ends.
    @param top_y: height of the top of the arch.
    @returns: the stroke points.
    """
    radius_x = (right_x - left_x) / 2
    center_y = top_y - ARCH_RADIUS_Y
    return (
        [(left_x, center_y)] + arc(left_x + radius_x, center_y, radius_x, ARCH_RADIUS_Y, 180, 0) + [(right_x, base_y)]
    )


def _bowl(left_x, right_x, top_y):
    """Return the bowl of a u: down from `top_y` at the left, under the bottom, up to the start of the right stem.

    @param left_x: x of the left side.
    @param right_x: x of the right stem.
    @param top_y: height where the left side starts.
    @returns: the stroke points; the last point lies on the right stem at the height where the bowl meets it.
    """
    radius_x = (right_x - left_x) / 2
    return [(left_x, top_y)] + arc(left_x + radius_x, ARCH_RADIUS_Y, radius_x, ARCH_RADIUS_Y, 180, 360)


# Letters: character -> (advance width in cap heights, components).
LETTERS = {
    "C": (0.76, [Strokes([arc(0.42, 0.5, 0.4, 0.5, 48, 312)])]),
    "D": (0.7, [Strokes([[(0.06, 0.0), (0.06, 1.0), (0.3, 1.0)] + arc(0.3, 0.5, 0.36, 0.5, 90, -90) + [(0.06, 0.0)]])]),
    "E": (0.52, [Strokes([[(0.5, 1.0), (0.06, 1.0), (0.06, 0.0), (0.5, 0.0)], [(0.06, 0.52), (0.44, 0.52)]])]),
    "G": (0.82, [Strokes([arc(0.42, 0.5, 0.4, 0.5, 46, 360) + [(0.82, 0.5), (0.5, 0.5)]])]),
    "I": (0.12, [Strokes([[(0.06, 0.0), (0.06, 1.0)]])]),
    "K": (0.6, [Strokes([[(0.06, 0.0), (0.06, 1.0)], [(0.56, 1.0), (0.06, 0.4)], [(0.25, 0.63), (0.6, 0.0)]])]),
    "M": (0.84, [Strokes([[(0.06, 0.0), (0.06, 1.0), (0.42, 0.22), (0.78, 1.0), (0.78, 0.0)]])]),
    "O": (0.84, [Strokes([ellipse(0.42, 0.5, 0.4, 0.5)])]),
    "R": (
        0.6,
        [
            Strokes(
                [
                    [(0.06, 0.0), (0.06, 1.0), (0.3, 1.0)] + arc(0.3, 0.745, 0.24, 0.255, 90, -90) + [(0.06, 0.49)],
                    [(0.3, 0.49), (0.58, 0.0)],
                ]
            )
        ],
    ),
    "V": (0.66, [Strokes([[(0.0, 1.0), (0.33, 0.0), (0.66, 1.0)]])]),
    "d": (0.54, [Strokes([ellipse(0.25, 0.36, 0.24, 0.36), [(0.49, 0.0), (0.49, 1.0)]])]),
    "e": (0.52, [Strokes([[(0.03, 0.37), (0.49, 0.37)] + arc(0.26, 0.36, 0.23, 0.36, 0, 318)])]),
    "f": (
        0.4,
        [
            Strokes(
                [
                    [(0.14, 0.0), (0.14, 0.76)] + arc(0.36, 0.76, 0.22, 0.24, 180, 70),
                    [(0.0, X_HEIGHT), (0.36, X_HEIGHT)],
                ]
            )
        ],
    ),
    "h": (0.52, [Strokes([[(0.05, 0.0), (0.05, 1.0)], _arch(0.05, 0.47, 0.0, X_HEIGHT)])]),
    "i": (0.12, [Strokes([[(0.06, 0.0), (0.06, X_HEIGHT)]]), Strokes([[(0.06, DOT_HEIGHT)]])]),
    "l": (0.12, [Strokes([[(0.06, 0.0), (0.06, 1.0)]])]),
    "n": (0.52, [Strokes([[(0.05, 0.0), (0.05, X_HEIGHT)], _arch(0.05, 0.47, 0.0, X_HEIGHT)])]),
    "o": (0.54, [Strokes([ellipse(0.27, 0.36, 0.25, 0.36)])]),
    "t": (
        0.36,
        [
            Strokes(
                [
                    [(0.13, 0.94), (0.13, 0.16)] + arc(0.29, 0.16, 0.16, 0.16, 180, 280),
                    [(0.0, X_HEIGHT), (0.33, X_HEIGHT)],
                ]
            )
        ],
    ),
    "u": (0.52, [Strokes([_bowl(0.05, 0.47, X_HEIGHT), [(0.47, X_HEIGHT), (0.47, 0.0)]])]),
    "x": (0.5, [Strokes([[(0.02, X_HEIGHT), (0.48, 0.0)], [(0.48, X_HEIGHT), (0.02, 0.0)]])]),
}


def _star(outer, inner, points):
    """Return a star polygon with its first tip pointing up.

    @param outer: radius of the tips.
    @param inner: radius of the notches between the tips.
    @param points: number of tips.
    @returns: the polygon, alternating tip and notch.
    """
    result = []
    for index in range(points * 2):
        radius = outer if index % 2 == 0 else inner
        angle = math.pi / 2 + math.pi * index / points
        result.append((radius * math.cos(angle), radius * math.sin(angle)))
    return result


def _triangle_left(tip_x, base_x, half_height):
    """Return a triangle that points left, with its tip at `tip_x` on the x axis.

    @param tip_x: x of the tip.
    @param base_x: x of the vertical base.
    @param half_height: half the length of the base.
    @returns: the three corners.
    """
    return [(base_x, half_height), (tip_x, 0.0), (base_x, -half_height)]


def _mirrored_x(points):
    """Return the points mirrored at the y axis.

    @param points: the points.
    @returns: the mirrored points.
    """
    return [(-x, y) for x, y in points]


def _bar(length, thickness):
    """Return a flat bar with round ends, centered on the origin.

    @param length: length from end to end.
    @param thickness: height, which is also the diameter of the round ends.
    @returns: the polygon.
    """
    radius = thickness / 2
    straight = length / 2 - radius
    return arc(straight, 0.0, radius, radius, -90, 90) + arc(-straight, 0.0, radius, radius, 90, 270)


# Icons: name -> components, in the icon box of height 1 centered on the origin.
ICONS = {
    "play": [Fill([(-0.4, 0.5), (0.47, 0.0), (-0.4, -0.5)])],
    "pause": [Fill([(x0, 0.5), (x0, -0.5), (x0 + 0.27, -0.5), (x0 + 0.27, 0.5)]) for x0 in (-0.39, 0.12)],
    "rewind": [Fill(_triangle_left(-0.84, -0.02, 0.5)), Fill(_triangle_left(0.0, 0.82, 0.5))],
    "fastForward": [
        Fill(_mirrored_x(_triangle_left(-0.84, -0.02, 0.5))),
        Fill(_mirrored_x(_triangle_left(0.0, 0.82, 0.5))),
    ],
    "record": [Fill(arc(0.0, 0.0, 0.5, 0.5, 0, 360)[:-1])],
    "stop": [Fill([(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)])],
    "favorite": [Fill(_star(0.56, 0.23, 5))],
    "home": [
        Fill(
            [
                (-0.5, 0.02),
                (0.0, 0.5),
                (0.5, 0.02),
                (0.37, 0.02),
                (0.37, -0.5),
                (0.09, -0.5),
                (0.09, -0.18),
                (-0.09, -0.18),
                (-0.09, -0.5),
                (-0.37, -0.5),
                (-0.37, 0.02),
            ]
        )
    ],
    "mute": [
        Fill([(-0.5, 0.15), (-0.28, 0.15), (-0.1, 0.42), (-0.1, -0.42), (-0.28, -0.15), (-0.5, -0.15)]),
        Strokes([[(0.06, -0.5), (0.44, 0.5)]]),
    ],
    "back": [
        Strokes(
            [
                [(-0.2, 0.47), (-0.45, 0.25), (-0.2, 0.03)],
                [(-0.45, 0.25), (0.15, 0.25)] + arc(0.15, 0.0, 0.25, 0.25, 90, -90) + [(-0.42, -0.25)],
            ]
        )
    ],
    "bar": [Fill(_bar(1.0, 0.14))],
}


def text(string, height, center):
    """Lay out a string of letters in model coordinates.

    @param string: the letters; each must be a key of `LETTERS`.
    @param height: cap height in millimeters.
    @param center: (x, y) of the center of the cap-height box of the whole string.
    @returns: the components of every letter, scaled and moved.
    """
    width = sum(LETTERS[char][0] for char in string) + LETTER_SPACING * (len(string) - 1)
    cursor = -width / 2
    components = []
    for char in string:
        advance, glyph = LETTERS[char]
        offset_x = cursor
        components.extend(
            transform(
                component, lambda x, y, dx=offset_x: (center[0] + (dx + x) * height, center[1] + (y - 0.5) * height)
            )
            for component in glyph
        )
        cursor += advance + LETTER_SPACING
    return components


def icon(name, size, center, stretch=(1.0, 1.0)):
    """Place an icon in model coordinates.

    @param name: a key of `ICONS`.
    @param size: height of the icon box in millimeters.
    @param center: (x, y) of the icon center.
    @param stretch: factors per axis on top of `size`, for example to lengthen a color bar.
    @returns: the scaled and moved components.
    """
    return [
        transform(component, lambda x, y: (center[0] + x * size * stretch[0], center[1] + y * size * stretch[1]))
        for component in ICONS[name]
    ]


def transform(component, mapping):
    """Return a component with every point moved by `mapping`.

    @param component: a `Strokes` or `Fill`.
    @param mapping: a function from (x, y) to the new (x, y).
    @returns: a component of the same kind.
    """
    if isinstance(component, Fill):
        return Fill([mapping(x, y) for x, y in component.outline])
    return Strokes([[mapping(x, y) for x, y in stroke] for stroke in component.strokes])
