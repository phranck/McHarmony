"""Plane outlines for the Touch model.

Every function returns a list of (x, y) points in millimeters that runs
counterclockwise and does not repeat its first point at the end. The layout
builds key caps, holes and the body from these outlines, and the generator
turns them into Forma extrusions.
"""

import math

#: Segments per quarter circle of a rounded corner. 8 keeps a 7 mm corner within 0.05 mm of the true arc,
#: which is below a sixth of a pixel at the largest render scale.
CORNER_SEGMENTS = 8

#: Segments of a full circle. 64 keeps a 5 mm circle within 0.02 mm of the true circle.
CIRCLE_SEGMENTS = 64

#: Points closer than this, in millimeters, count as one point. A rounded rectangle whose radius equals half its
#: height has no straight side, so its corner arcs meet in one point that must appear once.
DUPLICATE_POINT_DISTANCE = 1e-6

#: Halvings of an outline edge when its crossing with a curve is searched. 48 halvings of an edge shorter than
#: 200 mm leave an error below a nanometer.
CROSSING_BISECTIONS = 48

#: The corners of a rectangle in counterclockwise order, starting top right: the sign of their x and y offset from
#: the center, and the angle in degrees where their quarter circle starts.
CORNERS = ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270))


def without_duplicates(points):
    """Return a closed outline without consecutive points that coincide.

    @param points: the outline as a list of (x, y) tuples.
    @returns: the same outline with every point that lies within `DUPLICATE_POINT_DISTANCE` of its predecessor
        dropped, the closing pair included.
    """
    result = []
    for point in points:
        if not result or math.dist(point, result[-1]) > DUPLICATE_POINT_DISTANCE:
            result.append(point)
    if len(result) > 1 and math.dist(result[0], result[-1]) <= DUPLICATE_POINT_DISTANCE:
        result.pop()
    return result


def rounded_rect(cx, cy, width, height, radius, dilate=0.0):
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
        for index in range(CORNER_SEGMENTS + 1):
            angle = math.radians(start + 90 * index / CORNER_SEGMENTS)
            points.append(
                (cx + corner_x + corner_radius * math.cos(angle), cy + corner_y + corner_radius * math.sin(angle))
            )
    return without_duplicates(points)


def circle(cx, cy, radius, dilate=0.0):
    """Return a circle grown outward by `dilate`.

    @param cx: x of the center.
    @param cy: y of the center.
    @param radius: radius before growing.
    @param dilate: distance added to the radius.
    @returns: the counterclockwise outline with `CIRCLE_SEGMENTS` points.
    """
    return [
        (
            cx + (radius + dilate) * math.cos(2 * math.pi * index / CIRCLE_SEGMENTS),
            cy + (radius + dilate) * math.sin(2 * math.pi * index / CIRCLE_SEGMENTS),
        )
        for index in range(CIRCLE_SEGMENTS)
    ]


def turned_45(points, center):
    """Return an outline turned counterclockwise by 45 degrees around `center`.

    @param points: the outline.
    @param center: the (x, y) point it turns around.
    @returns: the turned outline, still counterclockwise.
    """
    cos45 = math.cos(math.pi / 4)
    return [
        (center[0] + (x - center[0] - (y - center[1])) * cos45, center[1] + (x - center[0] + (y - center[1])) * cos45)
        for x, y in points
    ]


def counterclockwise(points):
    """Return the outline in counterclockwise order.

    @param points: a simple closed outline in either order.
    @returns: the outline itself when its signed area is positive, otherwise the outline reversed.
    """
    area = sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1], strict=True))
    return list(points) if area > 0 else list(reversed(points))


def mirrored_half(half):
    """Return the full outline of a shape that is symmetric about the y axis.

    @param half: the right half as a list of (x, y) points running from the top of the axis (x = 0) down the right
        side to the bottom of the axis (x = 0).
    @returns: the counterclockwise full outline, with each point on the axis once.
    """
    left = [(-x, y) for x, y in half[1:-1]]
    return counterclockwise(without_duplicates(list(half) + list(reversed(left))))


def clip_above_curve(points, curve, samples):
    """Return the part of a symmetric outline that lies above a curve y = curve(x).

    The outline must cross the curve exactly twice, once on each side, as a
    body outline does when a horizontal-ish line runs across it.

    @param points: the counterclockwise outline.
    @param curve: a function that returns the y of the curve for an x.
    @param samples: number of points that approximate the curve between the two crossings.
    @returns: the counterclockwise outline of the region above the curve.
    """

    def side(point):
        return point[1] - curve(point[0])

    # Starting at the topmost point puts the part above the curve at the start of the walk, so the first crossing
    # found is the one where the outline leaves the region.
    top = max(range(len(points)), key=lambda index: points[index][1])
    points = points[top:] + points[:top]
    kept = []
    crossings = []
    count = len(points)
    for index, current in enumerate(points):
        following = points[(index + 1) % count]
        if side(current) >= 0:
            kept.append(current)
        if (side(current) >= 0) != (side(following) >= 0):
            # The crossing of an outline edge with the curve is found by halving the edge until the halves agree to
            # far below a micrometer.
            low, high = 0.0, 1.0
            for _ in range(CROSSING_BISECTIONS):
                ratio = (low + high) / 2
                point = (
                    current[0] + (following[0] - current[0]) * ratio,
                    current[1] + (following[1] - current[1]) * ratio,
                )
                if (side(point) >= 0) == (side(current) >= 0):
                    low = ratio
                else:
                    high = ratio
            kept.append(point)
            crossings.append(len(kept) - 1)
    if len(crossings) != 2:
        raise ValueError(f"the outline crosses the curve {len(crossings)} times, expected 2")
    # In counterclockwise order the outline goes down the left side, so the first crossing leaves the region and the
    # second enters it again. The curve between them closes the region, running from left to right.
    leave, enter = crossings
    x_start, x_end = kept[leave][0], kept[enter][0]
    bridge = [
        (x_start + (x_end - x_start) * index / samples, curve(x_start + (x_end - x_start) * index / samples))
        for index in range(1, samples)
    ]
    return without_duplicates(kept[: leave + 1] + bridge + kept[enter:])
