"""Plane outlines for the Touch model.

Every function returns a list of (x, y) points in millimeters that runs
counterclockwise and does not repeat its first point at the end. The layout
builds key caps, holes and the body from these outlines, and the generator
turns them into Forma extrusions.
"""

import math
from typing import NamedTuple

#: Segments per quarter circle of a rounded corner. 8 keeps a 7 mm corner within 0.05 mm of the true arc,
#: which is below a sixth of a pixel at the largest render scale.
CORNER_SEGMENTS = 8

#: Segments of a full circle. 64 keeps a 5 mm circle within 0.02 mm of the true circle.
CIRCLE_SEGMENTS = 64


class Resolution(NamedTuple):
    """How finely an outline approximates its arcs.

    @property corner_segments: segments per quarter circle of a rounded corner.
    @property circle_segments: segments of a full circle.
    """

    corner_segments: int
    circle_segments: int


#: The resolution the model is built with.
MODEL_RESOLUTION = Resolution(CORNER_SEGMENTS, CIRCLE_SEGMENTS)

#: Points closer than this, in millimeters, count as one point. A rounded rectangle whose radius equals half its
#: height has no straight side, so its corner arcs meet in one point that must appear once.
DUPLICATE_POINT_DISTANCE = 1e-6

#: The corners of a rectangle in counterclockwise order, starting top right: the sign of their x and y offset from
#: the center, and the angle in degrees where their quarter circle starts.
CORNERS = ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270))


def without_duplicates(points, keep_closing_point=False):
    """Return a list of points without consecutive points that coincide.

    @param points: the outline or stroke as a list of (x, y) tuples.
    @param keep_closing_point: what happens when the last point coincides with the first. False, the default, drops
        it, as an outline wants. True keeps it and makes it exactly equal to the first point, as a closed stroke wants:
        Forma's tube treats a path as closed only when its ends are equal.
    @returns: the points with every point that lies within `DUPLICATE_POINT_DISTANCE` of its predecessor dropped.
    """
    result = []
    for point in points:
        if not result or math.dist(point, result[-1]) > DUPLICATE_POINT_DISTANCE:
            result.append(point)
    if len(result) > 1 and math.dist(result[0], result[-1]) <= DUPLICATE_POINT_DISTANCE:
        if keep_closing_point:
            result[-1] = result[0]
        else:
            result.pop()
    return result


def rounded_rect(cx, cy, width, height, radius, dilate=0.0, resolution=MODEL_RESOLUTION):
    """Return a rectangle with rounded corners, grown outward by `dilate`.

    @param cx: x of the center.
    @param cy: y of the center.
    @param width: full width before growing.
    @param height: full height before growing.
    @param radius: corner radius before growing, either one value for all corners or a tuple of four in the order
        top right, top left, bottom left, bottom right. Each is limited to half the shorter side, which turns a shape
        with equal radii into a stadium.
    @param dilate: distance by which every edge moves outward; a negative value shrinks the shape. Growing adds it to
        every radius as well, so the result is the true offset of the original outline.
    @param resolution: how finely the corners follow their arcs; MODEL_RESOLUTION, the default, is the model's.
    @returns: the counterclockwise outline.
    """
    half_w = width / 2 + dilate
    half_h = height / 2 + dilate
    radii = radius if isinstance(radius, tuple) else (radius,) * 4
    points = []
    for (sign_x, sign_y, start), corner_radius in zip(CORNERS, radii, strict=True):
        corner_radius = max(0.0, min(corner_radius + dilate, half_w, half_h))
        corner_x = sign_x * (half_w - corner_radius)
        corner_y = sign_y * (half_h - corner_radius)
        for index in range(resolution.corner_segments + 1):
            angle = math.radians(start + 90 * index / resolution.corner_segments)
            points.append(
                (cx + corner_x + corner_radius * math.cos(angle), cy + corner_y + corner_radius * math.sin(angle))
            )
    return without_duplicates(points)


def circle(cx, cy, radius, dilate=0.0, resolution=MODEL_RESOLUTION):
    """Return a circle grown outward by `dilate`.

    @param cx: x of the center.
    @param cy: y of the center.
    @param radius: radius before growing.
    @param dilate: distance added to the radius.
    @param resolution: how finely the outline follows the circle; MODEL_RESOLUTION, the default, is the model's.
    @returns: the counterclockwise outline with `resolution.circle_segments` points.
    """
    return [
        (
            cx + (radius + dilate) * math.cos(2 * math.pi * index / resolution.circle_segments),
            cy + (radius + dilate) * math.sin(2 * math.pi * index / resolution.circle_segments),
        )
        for index in range(resolution.circle_segments)
    ]


def turned_45(points, center):
    """Return an outline turned counterclockwise by 45 degrees around `center`.

    @param points: the outline.
    @param center: the (x, y) point it turns around.
    @returns: the turned outline, still counterclockwise.
    """
    cos45 = math.cos(math.pi / 4)
    return [
        (
            center[0] + (point_x - center[0] - (point_y - center[1])) * cos45,
            center[1] + (point_x - center[0] + (point_y - center[1])) * cos45,
        )
        for point_x, point_y in points
    ]


def counterclockwise(points):
    """Return the outline in counterclockwise order.

    @param points: a simple closed outline in either order.
    @returns: the outline itself when its signed area is positive, otherwise the outline reversed.
    """
    area = sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1], strict=True))
    return list(points) if area > 0 else list(reversed(points))


def mirrored_x(points):
    """Return points mirrored at the y axis.

    @param points: a list of (x, y) points.
    @returns: the points with every x negated, in the same order.
    """
    return [(-point_x, point_y) for point_x, point_y in points]


def mirrored_half(half):
    """Return the full outline of a shape that is symmetric about the y axis.

    @param half: the right half as a list of (x, y) points running from the top of the axis (x = 0) down the right
        side to the bottom of the axis (x = 0).
    @returns: the counterclockwise full outline, with each point on the axis once.
    """
    left = mirrored_x(half[1:-1])
    return counterclockwise(without_duplicates(list(half) + list(reversed(left))))
