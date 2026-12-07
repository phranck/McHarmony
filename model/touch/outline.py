"""Trace the outline of a key from the alpha channel of its rendered layer.

Masks are boolean numpy arrays in image order: the pixel in row r and column c
covers x from c to c + 1 and y from r to r + 1, with y pointing down.
"""

import numpy as np

#: Alpha from which a pixel belongs to a key. It is low, so the outline takes in the key's soft edge, and high enough
#: to leave out the faint noise of the denoiser.
ALPHA_THRESHOLD = 0.1


def edge_loops(mask):
    """Return the closed loops of pixel edges that separate the mask's foreground from its background.

    Every edge is directed so the foreground lies on its right on screen,
    which makes outer loops run clockwise. Where two foreground pixels touch
    only at a corner, the walk turns right, which keeps them apart.

    @param mask: the boolean mask.
    @returns: a list of loops, each a list of (x, y) grid corners without the closing repeat.
    """
    padded = np.pad(mask, 1)
    following = {}
    rows, cols = np.nonzero(padded)
    for row, col in zip(rows.tolist(), cols.tolist(), strict=True):
        left, top = col - 1, row - 1
        corners = ((left, top), (left + 1, top), (left + 1, top + 1), (left, top + 1))
        neighbors = (padded[row - 1, col], padded[row, col + 1], padded[row + 1, col], padded[row, col - 1])
        for side, neighbor in enumerate(neighbors):
            if not neighbor:
                following.setdefault(corners[side], []).append(corners[(side + 1) % 4])
    loops = []
    while following:
        start = min(following)
        loop = [start]
        previous, current = start, take(following, start, None)
        while current != start:
            loop.append(current)
            heading = (current[0] - previous[0], current[1] - previous[1])
            previous, current = current, take(following, current, heading)
        loops.append(loop)
    return loops


def take(following, point, heading):
    """Remove and return the edge that leaves `point`, preferring a right turn where two edges leave it.

    @param following: map from a grid corner to the corners its unused edges lead to; it is changed in place.
    @param point: the corner the walk stands on.
    @param heading: the direction the walk arrived in, or None at the start of a loop.
    @returns: the corner the chosen edge leads to.
    """
    choices = following[point]
    choice = choices[0]
    if heading is not None and len(choices) > 1:
        right = (-heading[1], heading[0])
        choice = next((end for end in choices if (end[0] - point[0], end[1] - point[1]) == right), choice)
    choices.remove(choice)
    if not choices:
        del following[point]
    return choice


def area(loop):
    """Return the area a loop encloses, in square pixels."""
    points = np.asarray(loop, dtype=float)
    return (
        abs(float(np.dot(points[:, 0], np.roll(points[:, 1], -1)) - np.dot(points[:, 1], np.roll(points[:, 0], -1))))
        / 2
    )


def corners_only(loop):
    """Return the points of a loop where its direction changes, dropping those in the middle of straight runs."""
    count = len(loop)
    result = []
    for index, point in enumerate(loop):
        before, after = loop[index - 1], loop[(index + 1) % count]
        if (point[0] - before[0]) * (after[1] - point[1]) != (point[1] - before[1]) * (after[0] - point[0]):
            result.append(point)
    return result


def simplify(points, tolerance):
    """Simplify an open polyline with the Douglas-Peucker method.

    @param points: the polyline, at least two points.
    @param tolerance: the largest distance a dropped point may have from the simplified line.
    @returns: the simplified polyline with the same first and last point.
    """
    if len(points) < 3:
        return list(points)
    start, end = np.asarray(points[0], dtype=float), np.asarray(points[-1], dtype=float)
    inner = np.asarray(points[1:-1], dtype=float)
    direction = end - start
    length = float(np.hypot(*direction))
    if length == 0:
        distances = np.hypot(inner[:, 0] - start[0], inner[:, 1] - start[1])
    else:
        distances = np.abs(direction[0] * (inner[:, 1] - start[1]) - direction[1] * (inner[:, 0] - start[0])) / length
    farthest = int(np.argmax(distances)) + 1
    if distances[farthest - 1] <= tolerance:
        return [points[0], points[-1]]
    return simplify(points[: farthest + 1], tolerance)[:-1] + simplify(points[farthest:], tolerance)


def simplify_loop(loop, tolerance):
    """Simplify a closed loop by splitting it at its first point and at the point farthest from that one."""
    first = loop[0]
    far = max(range(len(loop)), key=lambda index: (loop[index][0] - first[0]) ** 2 + (loop[index][1] - first[1]) ** 2)
    return simplify(loop[: far + 1], tolerance)[:-1] + simplify(loop[far:] + [first], tolerance)[:-1]


def exclusive_masks(alphas):
    """Return one mask per alpha image, where each pixel belongs only to the image that is most opaque there.

    Keys cut from one cap, such as the directions of the four way pad, share
    the pixels of their soft edges. Giving each such pixel to one key keeps
    the outlines from overlapping.

    @param alphas: alpha images of equal size, one per key.
    @returns: the masks in the same order.
    """
    stack = np.stack(alphas)
    owner = np.argmax(stack, axis=0)
    return [(alpha >= ALPHA_THRESHOLD) & (owner == index) for index, alpha in enumerate(alphas)]


def trace(mask, tolerance):
    """Return the simplified outer outline of the largest region of a mask.

    @param mask: the key's mask.
    @param tolerance: the largest distance in pixels between the traced pixel edges and the returned polygon.
    @returns: the polygon as a list of (x, y) points, and the number of further loops, which are separate regions or
        holes; 0 for a key that renders as one solid piece.
    """
    loops = sorted(edge_loops(mask), key=area, reverse=True)
    return simplify_loop(corners_only(loops[0]), tolerance), len(loops) - 1


def hull(mask):
    """Return the convex hull around every foreground pixel of a mask.

    A printed icon such as a star has thin tips and gaps, so its traced
    outline makes a poor target; the hull encloses the whole icon.

    @param mask: the key's mask.
    @returns: the hull as a list of (x, y) pixel corners, clockwise on screen like a traced outline.
    """
    points = sorted({corner for loop in edge_loops(mask) for corner in corners_only(loop)})

    def turn(origin, first, second):
        """Return the cross product of `first - origin` and `second - origin`.

        @returns: a positive value when the path origin, first, second turns counterclockwise in the mathematical
            sense, which is clockwise on screen with y pointing down, 0 when the points lie on a line, and a negative
            value otherwise.
        """
        return (first[0] - origin[0]) * (second[1] - origin[1]) - (first[1] - origin[1]) * (second[0] - origin[0])

    lower, upper = [], []
    for point in points:
        while len(lower) >= 2 and turn(lower[-2], lower[-1], point) <= 0:
            lower.pop()
        lower.append(point)
    for point in reversed(points):
        while len(upper) >= 2 and turn(upper[-2], upper[-1], point) <= 0:
            upper.pop()
        upper.append(point)
    return lower[:-1] + upper[:-1]


def inside(polygon, width, height):
    """Return a boolean image that is true at every pixel whose center lies inside the polygon.

    @param polygon: the polygon in pixel coordinates.
    @param width: image width in pixels.
    @param height: image height in pixels.
    @returns: the image, with the even-odd rule deciding inside.
    """
    grid_x, grid_y = np.meshgrid(np.arange(width) + 0.5, np.arange(height) + 0.5)
    result = np.zeros((height, width), dtype=bool)
    for index, (x0, y0) in enumerate(polygon):
        x1, y1 = polygon[(index + 1) % len(polygon)]
        if y0 == y1:
            continue
        crosses = (grid_y >= min(y0, y1)) & (grid_y < max(y0, y1))
        result ^= crosses & (grid_x < x0 + (grid_y - y0) * (x1 - x0) / (y1 - y0))
    return result
