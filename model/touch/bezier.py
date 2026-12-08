"""Cubic Bézier paths: fit them to a polyline, and flatten them back into one.

A path is a dict as `buttons.json` stores it: `start`, its first point as [x, y], and `curves`, one list
[x1, y1, x2, y2, x, y] per cubic segment with its two control points and its end point. A closed path ends where it
starts. Everything here needs numpy alone, so `keypaths.py`, which writes the paths, and `verify.py`, which runs in
Blender's Python, both use it.
"""

import numpy as np

#: Turn in degrees between two neighboring segments of a polyline from which their shared point counts as a corner,
#: where a path may change direction without a smooth tangent. A rounded corner of the layout's smallest radius, 1.1
#: @1x pixels around a ring, turns by less than 15 degrees between points a quarter pixel apart.
CORNER_TURN_DEG = 35
#: A fit whose largest distance from its points lies below this many times the tolerance is improved by moving the
#: points' parameters before the polyline is split, after the method of Philip J. Schneider in Graphics Gems (1990).
REPARAMETERIZE_FACTOR = 4
#: Largest number of those improvements per fit.
REPARAMETERIZE_STEPS = 20
#: A control point lies this fraction of its segment's chord from its end when the least squares fit gives none,
#: which makes the segment a straight line when both tangents point along the chord.
FALLBACK_HANDLE = 1 / 3
#: Points evaluated per cubic segment when a path is flattened.
FLATTEN_STEPS = 32
#: Decimals of a coordinate in a written path, a thousandth of an @1x pixel.
DECIMALS = 3


def point_at(curve, parameter):
    """Return the points of one cubic segment at the given parameters.

    @param curve: array of shape (4, 2), the start, the two control points and the end.
    @param parameter: array of parameters from 0 to 1.
    @returns: array of shape (n, 2).
    """
    along = np.asarray(parameter, dtype=float)[:, None]
    rest = 1 - along
    return rest**3 * curve[0] + 3 * rest**2 * along * curve[1] + 3 * rest * along**2 * curve[2] + along**3 * curve[3]


def derivatives(curve, parameter):
    """Return the first and the second derivative of one cubic segment at the given parameters.

    @param curve: array of shape (4, 2), the start, the two control points and the end.
    @param parameter: array of parameters from 0 to 1.
    @returns: two arrays of shape (n, 2).
    """
    along = np.asarray(parameter, dtype=float)[:, None]
    rest = 1 - along
    first = 3 * (
        rest**2 * (curve[1] - curve[0]) + 2 * rest * along * (curve[2] - curve[1]) + along**2 * (curve[3] - curve[2])
    )
    second = 6 * (rest * (curve[2] - 2 * curve[1] + curve[0]) + along * (curve[3] - 2 * curve[2] + curve[1]))
    return first, second


def unit(vector):
    """Return a vector scaled to length 1.

    @param vector: array of shape (2,), not of length 0.
    @returns: array of shape (2,).
    """
    return vector / np.hypot(*vector)


def chord_parameters(points):
    """Return a parameter from 0 to 1 for every point, in proportion to the polyline's length up to it.

    @param points: array of shape (n, 2), a polyline of nonzero length.
    @returns: array of shape (n,), 0 at the first point and 1 at the last.
    """
    lengths = np.concatenate([[0.0], np.cumsum(np.hypot(*np.diff(points, axis=0).T))])
    return lengths / lengths[-1]


def least_squares_curve(points, parameters, start_tangent, end_tangent):
    """Return the cubic segment from the first to the last point whose handles follow the given tangents and whose
    points at `parameters` lie closest to `points` in the least squares sense.

    @param points: array of shape (n, 2).
    @param parameters: array of shape (n,), the parameter of every point.
    @param start_tangent: unit vector the segment leaves its start along.
    @param end_tangent: unit vector from the end back along the segment.
    @returns: array of shape (4, 2).
    """
    first, last = points[0], points[-1]
    along = parameters[:, None]
    rest_weight = 1 - along
    along_start = start_tangent * (3 * rest_weight**2 * along)
    along_end = end_tangent * (3 * rest_weight * along**2)
    rest = points - point_at(np.array([first, first, last, last]), parameters)
    c00 = float((along_start * along_start).sum())
    c01 = float((along_start * along_end).sum())
    c11 = float((along_end * along_end).sum())
    x0 = float((along_start * rest).sum())
    x1 = float((along_end * rest).sum())
    determinant = c00 * c11 - c01 * c01
    chord = float(np.hypot(*(last - first)))
    handle_start = handle_end = chord * FALLBACK_HANDLE
    if abs(determinant) > np.finfo(float).eps:
        solved_start = (x0 * c11 - x1 * c01) / determinant
        solved_end = (c00 * x1 - c01 * x0) / determinant
        if solved_start > 0 and solved_end > 0:
            handle_start, handle_end = solved_start, solved_end
    return np.array([first, first + start_tangent * handle_start, last + end_tangent * handle_end, last])


def largest_error(points, curve, parameters):
    """Return the largest distance between a point and the segment at its parameter, and that point's index.

    @param points: array of shape (n, 2).
    @param curve: array of shape (4, 2).
    @param parameters: array of shape (n,), the parameter of every point.
    @returns: the distance as a float and the index as an int.
    """
    distances = np.hypot(*(point_at(curve, parameters) - points).T)
    index = int(np.argmax(distances))
    return float(distances[index]), index


def improved_parameters(points, curve, parameters):
    """Return the parameters moved by one Newton step toward the segment's points nearest to `points`.

    @param points: array of shape (n, 2).
    @param curve: array of shape (4, 2).
    @param parameters: array of shape (n,), the current parameter of every point.
    @returns: array of shape (n,), clipped to 0 to 1.
    """
    offset = point_at(curve, parameters) - points
    first, second = derivatives(curve, parameters)
    numerator = (offset * first).sum(axis=1)
    denominator = (first * first).sum(axis=1) + (offset * second).sum(axis=1)
    safe = np.abs(denominator) > np.finfo(float).eps
    result = parameters.copy()
    result[safe] -= numerator[safe] / denominator[safe]
    return np.clip(result, 0.0, 1.0)


def fit_smooth(points, start_tangent, end_tangent, tolerance):
    """Return cubic segments that follow a polyline without corners within `tolerance`.

    The polyline is split at the point that the segment misses most until
    every piece fits; neighboring pieces share the tangent there, so the
    segments join smoothly.

    @param points: array of shape (n, 2), at least two points.
    @param start_tangent: unit vector the polyline leaves its first point along.
    @param end_tangent: unit vector from the last point back along the polyline.
    @param tolerance: largest allowed distance between a point and the segments.
    @returns: a list of arrays of shape (4, 2).
    """
    if len(points) == 2:
        handle = float(np.hypot(*(points[1] - points[0]))) * FALLBACK_HANDLE
        return [np.array([points[0], points[0] + start_tangent * handle, points[1] + end_tangent * handle, points[1]])]
    parameters = chord_parameters(points)
    curve = least_squares_curve(points, parameters, start_tangent, end_tangent)
    error, split = largest_error(points, curve, parameters)
    if error <= tolerance:
        return [curve]
    if error <= tolerance * REPARAMETERIZE_FACTOR:
        for _step in range(REPARAMETERIZE_STEPS):
            parameters = improved_parameters(points, curve, parameters)
            curve = least_squares_curve(points, parameters, start_tangent, end_tangent)
            error, split = largest_error(points, curve, parameters)
            if error <= tolerance:
                return [curve]
    split = min(max(split, 1), len(points) - 2)
    middle = unit(points[split - 1] - points[split + 1])
    return fit_smooth(points[: split + 1], start_tangent, middle, tolerance) + fit_smooth(
        points[split:], -middle, end_tangent, tolerance
    )


def corner_indices(points, closed):
    """Return the indices of the points where the polyline turns by more than CORNER_TURN_DEG.

    @param points: array of shape (n, 2) without repeated points.
    @param closed: whether the polyline returns to its first point; an open one has no corner at either end.
    @returns: a list of indices in ascending order.
    """
    before = points - np.roll(points, 1, axis=0)
    after = np.roll(points, -1, axis=0) - points
    cross = before[:, 0] * after[:, 1] - before[:, 1] * after[:, 0]
    turn = np.degrees(np.abs(np.arctan2(cross, (before * after).sum(axis=1))))
    corners = np.nonzero(turn > CORNER_TURN_DEG)[0]
    if not closed:
        corners = corners[(corners > 0) & (corners < len(points) - 1)]
    return corners.tolist()


def fit_path(points, closed, tolerance):
    """Return a path of cubic segments that follows a polyline within `tolerance`.

    The polyline is cut at its corners, and every run between two corners is
    fitted on its own. A closed polyline without corners is cut at its first
    point and at the point halfway along it, each with the tangent of its
    neighbors, so the path closes smoothly.

    @param points: array of shape (n, 2), without a repeated closing point. Neighboring points should lie closer
        than the radius of the tightest bend, so the corner test and the tangents see the curve.
    @param closed: whether the polyline returns to its first point.
    @param tolerance: largest allowed distance between a point and the path.
    @returns: the path as `buttons.json` stores it, with coordinates rounded to DECIMALS.
    """
    points = np.asarray(points, dtype=float)
    count = len(points)
    corners = corner_indices(points, closed)
    smooth_cuts = closed and not corners
    if closed:
        first = corners[0] if corners else 0
        cuts = [index - first for index in corners] if corners else [0, count // 2]
        points = np.roll(points, -first, axis=0)
        cuts.append(count)
    else:
        cuts = [0] + corners + [count - 1]

    def through(index):
        """Return the unit tangent of a closed polyline at a point, from its two neighbors."""
        return unit(points[(index + 1) % count] - points[(index - 1) % count])

    walk = np.vstack([points, points[:1]]) if closed else points
    curves = []
    for start, end in zip(cuts, cuts[1:], strict=False):
        run = walk[start : end + 1]
        start_tangent = through(start) if smooth_cuts else unit(run[1] - run[0])
        end_tangent = -through(end) if smooth_cuts else unit(run[-2] - run[-1])
        curves.extend(fit_smooth(run, start_tangent, end_tangent, tolerance))
    return {
        "start": [round(float(value), DECIMALS) for value in points[0]],
        "curves": [[round(float(value), DECIMALS) for value in curve[1:].ravel()] for curve in curves],
    }


def segments(path):
    """Return the cubic segments of a path, each starting where the previous one ends.

    @param path: a path as `buttons.json` stores it.
    @returns: a list of arrays of shape (4, 2).
    """
    result = []
    start = np.asarray(path["start"], dtype=float)
    for values in path["curves"]:
        rest = np.asarray(values, dtype=float).reshape(3, 2)
        result.append(np.vstack([start, rest]))
        start = rest[-1]
    return result


def flatten(path, steps=FLATTEN_STEPS):
    """Return points along a path, `steps` per cubic segment, without repeating the end of one at the start of the
    next.

    @param path: a path as `buttons.json` stores it.
    @param steps: points per segment; FLATTEN_STEPS by default.
    @returns: a list of (x, y) tuples, starting at the path's start; a closed path's last point equals its start.
    """
    parameters = np.linspace(0.0, 1.0, steps + 1)[1:]
    points = [tuple(path["start"])]
    for curve in segments(path):
        points.extend(map(tuple, point_at(curve, parameters).tolist()))
    return points
