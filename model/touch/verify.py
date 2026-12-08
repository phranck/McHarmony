"""Measure the renders, check the outline JSON against them and compare both with a front photo.

Usage:
    blender --background --factory-startup --python verify.py -- <renders directory> <overlay png> [<front photo>]

Prints the measured body size, the coverage of every outline, overlaps
between outlines, and the key ids missing from or added to the layout. Checks
that every image exists in every scale at the size its rectangle gives, that
the display area of the base image is transparent, that no key layer is cut
off at the edge of its rectangle, and that the renders stay within their size
budget. Writes the @2x base render with every outline
drawn on it.

With a front photo, a straight top view of the real Touch whose image edges
touch the body on all four sides, it also measures how well the render's
silhouette and every key outline match the photo, and writes the overlay over
the photo instead.

Exits with status 1 when a check fails.
"""

import json
import math
import sys
from pathlib import Path
from typing import NamedTuple

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

import bezier  # noqa: E402
import images  # noqa: E402
import layout  # noqa: E402
import pipeline  # noqa: E402
from images import ALPHA_CHANNEL, COLOR_CHANNELS  # noqa: E402
from pipeline import LayerState  # noqa: E402

#: The scale the checks run on.
CHECK_SCALE = 2
#: Share of a key's rendered alpha that its outline must cover, grown by OUTLINE_TOLERANCE.
REQUIRED_COVERAGE = 0.99
#: Distance in @1x pixels by which an outline is grown before its coverage is measured. The outline is the key's exact
#: edge, and the pixel filter spreads that edge over the pixel on either side of it. It stays below `ringGap` in
#: `buttons.json`, because no pixel of another key may lie under a ring, so a key's soft edge ends before the gap does.
OUTLINE_TOLERANCE = 0.4
#: Alpha from which a render pixel counts as part of the body or of a key.
OPAQUE = 0.5
#: Pixel centers whose distance to a line is measured at once, which bounds the memory of the measurement.
DISTANCE_CHUNK = 512
#: Allowed deviation of the measured body size from the official size, as a fraction.
SIZE_TOLERANCE = 0.01
#: Overlay color behind the transparent render, as RGB from 0 to 1.
OVERLAY_BACKGROUND = (0.12, 0.12, 0.13)
#: Overlay color of the outline lines, as RGB from 0 to 1.
OVERLAY_LINE = (0.2, 0.85, 1.0)
#: Opacity of the render over the photo in the overlay.
OVERLAY_RENDER_OPACITY = 0.5
#: Line points drawn per pixel of an outline edge, so a line has no gaps.
LINE_STEPS_PER_PIXEL = 2
#: Pixels along the inside of the display rectangle that may keep some alpha, because the pixel filter spreads the
#: display's edge over them. Every pixel farther inside must be fully transparent.
DISPLAY_EDGE_PIXELS = 1
#: Largest size of the renders directory in bytes, 35 MiB, because the app embeds the renders.
RENDERS_BUDGET = 35 * 1024 * 1024
#: Photo pixels darker than this mean brightness belong to the body; the background is white.
PHOTO_BODY_BELOW = 0.9
#: Smallest share of the silhouettes of render and photo that must agree (intersection over union).
REQUIRED_SILHOUETTE_MATCH = 0.97
#: Fall of mean brightness per photo pixel from which a key's rim counts as found, where the key meets the darker
#: face.
PHOTO_EDGE_STRENGTH = 0.05
#: Spacing of the samples along an outline, in millimeters.
SAMPLE_SPACING_MM = 0.25
#: A sample closer than this to another key's outline lies on an edge two keys share, in millimeters. Two outlines
#: that share an edge lie within the allowed deviation of `keypaths.py` of each other, a fiftieth of an @1x pixel,
#: while the narrowest gap between two separate keys, OK and the four way pad, keeps their outlines 0.4 mm apart.
SHARED_EDGE_DISTANCE_MM = 0.12
#: Farthest distance searched for a key's rim along an outline's normal, on either side, in millimeters. It stays
#: below the distance from a key's edge to its label, whose own edges would otherwise be taken for the rim.
EDGE_SEARCH_MM = 1.2
#: Step of that search, in millimeters, below half a photo pixel.
EDGE_SEARCH_STEP_MM = 0.04
#: Largest allowed shift between one key outline and its key in the photo, in millimeters: two @1x pixels.
#: The photo is a product shot: the raised keys at the top end show part of their lower walls, which moves their rims
#: down by up to half a millimeter, and single keys sit up to 0.3 mm off the places that the symmetric model
#: gives them. Most keys misplaced by a millimeter exceed it, and REQUIRED_LAYOUT_SHIFT_MM catches the rest.
REQUIRED_KEY_SHIFT_MM = 2 / 3
#: Largest allowed shift of all key outlines together against the photo, in millimeters, one @1x pixel. It catches a
#: misplacement of the whole layout, which single keys could hide within their own limit.
REQUIRED_LAYOUT_SHIFT_MM = 1 / 3


#: Number of the arguments that every run needs: the renders directory and the overlay path. A photo may follow.
REQUIRED_ARGUMENTS = 2


class OutlineResult(NamedTuple):
    """How one button's outline matches its rendered key.

    @property button: the button's entry in `buttons.json`.
    @property coverage: share of the key's rendered alpha that the outline covers, from 0 to 1.
    @property spill: share of the outline's pixels where the key is less than OPAQUE, from 0 to 1.
    @property mask: the outline's pixels at CHECK_SCALE, a boolean array of the canvas size.
    @property alpha: the key's rendered alpha at CHECK_SCALE, an array of the canvas size.
    @property clockwise: whether the outline runs clockwise on screen, as `keypaths.py` writes every outline, so its
        outward normal lies on its left.
    """

    button: dict
    coverage: float
    spill: float
    mask: np.ndarray
    alpha: np.ndarray
    clockwise: bool


def arguments():
    """Return the renders directory, the overlay path and the photo path or None."""
    args = pipeline.script_arguments()
    photo = Path(args[REQUIRED_ARGUMENTS]) if len(args) > REQUIRED_ARGUMENTS else None
    return Path(args[0]), Path(args[1]), photo


def canvas_size(document):
    """Return the @1x canvas size as (width, height)."""
    return document["imageSize"]["width"], document["imageSize"]["height"]


def display_interior(display, scale):
    """Return the rows and columns of a base image that lie inside the display, apart from its soft edge.

    @param display: the display rectangle of `buttons.json` in @1x pixels.
    @param scale: the scale of the image.
    @returns: a pair of slices, rows first, that leaves out DISPLAY_EDGE_PIXELS along each side of the pixels the
        rectangle covers wholly.
    """
    left = math.ceil(display["x"] * scale) + DISPLAY_EDGE_PIXELS
    top = math.ceil(display["y"] * scale) + DISPLAY_EDGE_PIXELS
    right = math.floor((display["x"] + display["width"]) * scale) - DISPLAY_EDGE_PIXELS
    bottom = math.floor((display["y"] + display["height"]) * scale) - DISPLAY_EDGE_PIXELS
    return slice(top, bottom), slice(left, right)


def check_images(renders, document):
    """Return the problems with the image files, empty when every file is right.

    Every image must exist in every scale of the document. The base image has
    the canvas size, every layer the size of its rectangle, both times the
    scale. The base image is transparent inside the display area, where the
    app draws the screen. A layer must be transparent along its whole border,
    because a key that reaches the border of its rectangle is cut off there.
    """
    problems = []
    width, height = canvas_size(document)
    for scale in document["scales"]:
        path = renders / images.scaled_name(pipeline.BASE_IMAGE, scale)
        if not path.exists() or images.png_size(path) != (width * scale, height * scale):
            problems.append(f"size of {path.name}")
            continue
        if images.load_rgba(path)[display_interior(document["display"], scale) + (ALPHA_CHANNEL,)].any():
            problems.append(f"display area of {path.name} is not transparent")
    for button in document["buttons"]:
        rect = button["layer"]
        if rect["x"] < 0 or rect["y"] < 0 or rect["x"] + rect["width"] > width or rect["y"] + rect["height"] > height:
            problems.append(f"layer rectangle of {button['id']}")
        for state in LayerState:
            for scale in document["scales"]:
                path = renders / state / images.scaled_name(button["id"], scale)
                if not path.exists() or images.png_size(path) != (rect["width"] * scale, rect["height"] * scale):
                    problems.append(f"size of {state}/{path.name}")
                    continue
                alpha = images.load_rgba(path)[:, :, ALPHA_CHANNEL]
                if np.concatenate([alpha[0], alpha[-1], alpha[:, 0], alpha[:, -1]]).any():
                    problems.append(f"{state}/{path.name} reaches the edge of its rectangle")
    return problems


def renders_size(renders):
    """Return the size of every file in the renders directory together, in bytes."""
    return sum(path.stat().st_size for path in renders.rglob("*") if path.is_file())


def measure_body(alpha, document):
    """Return the body width and length in millimeters, measured on the base render at CHECK_SCALE.

    The width runs from the leftmost to the rightmost opaque column and the
    length from the topmost to the lowest opaque row, so the transparent
    display area inside the body does not shorten either.
    """
    opaque = alpha >= OPAQUE
    pixels_per_mm = document["pixelsPerMillimeter"] * CHECK_SCALE
    columns = np.nonzero(opaque.any(axis=0))[0]
    rows = np.nonzero(opaque.any(axis=1))[0]
    return (columns[-1] - columns[0] + 1) / pixels_per_mm, (rows[-1] - rows[0] + 1) / pixels_per_mm


def outline_polygon(button):
    """Return a button's outline as a polygon.

    @param button: the button's entry in `buttons.json`.
    @returns: a list of (x, y) points in @1x pixels along the outline path, without its closing point.
    """
    return bezier.flatten(button["outline"])[:-1]


def runs_clockwise(polygon):
    """Tell whether a polygon in image coordinates, with y growing downward, runs clockwise on screen.

    @param polygon: a list of (x, y) points.
    @returns: True when its signed area, by the shoelace formula, is positive.
    """
    points = np.asarray(polygon, dtype=float)
    return float(np.dot(points[:, 0], np.roll(points[:, 1], -1)) - np.dot(points[:, 1], np.roll(points[:, 0], -1))) > 0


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


def distances_to_segments(points, starts, ends):
    """Return the distance from every point to the nearest of the given segments.

    @param points: array of shape (n, 2).
    @param starts: array of shape (m, 2), the start of every segment.
    @param ends: array of shape (m, 2), the end of every segment.
    @returns: array of shape (n,).
    """
    direction = ends - starts
    length_squared = np.maximum((direction**2).sum(axis=1), np.finfo(float).tiny)
    result = np.empty(len(points))
    for first in range(0, len(points), DISTANCE_CHUNK):
        chunk = points[first : first + DISTANCE_CHUNK, None, :]
        ratio = np.clip(((chunk - starts) * direction).sum(axis=2) / length_squared, 0.0, 1.0)
        nearest = starts + direction * ratio[:, :, None]
        result[first : first + DISTANCE_CHUNK] = np.hypot(*(nearest - chunk).transpose(2, 0, 1)).min(axis=1)
    return result


def near_line(line, radius, shape):
    """Return the pixels at CHECK_SCALE whose centers lie within `radius` of a polyline.

    @param line: a list of (x, y) points in @1x pixels; consecutive points form the segments.
    @param radius: the distance in @1x pixels.
    @param shape: the (rows, columns) of the image at CHECK_SCALE.
    @returns: a boolean array of that shape.
    """
    points = np.asarray(line, dtype=float) * CHECK_SCALE
    reach = radius * CHECK_SCALE
    left, top = np.maximum(np.floor(points.min(axis=0) - reach).astype(int), 0)
    right, bottom = np.minimum(np.ceil(points.max(axis=0) + reach).astype(int), (shape[1], shape[0]))
    columns, rows = np.meshgrid(np.arange(left, right), np.arange(top, bottom))
    centers = np.column_stack([columns.ravel() + 0.5, rows.ravel() + 0.5])
    result = np.zeros(shape, dtype=bool)
    result[rows.ravel(), columns.ravel()] = distances_to_segments(centers, points[:-1], points[1:]) <= reach
    return result


def check_outlines(renders, document):
    """Return an `OutlineResult` per button.

    @param renders: the renders directory, whose lit layers give every key's alpha.
    @param document: `buttons.json` as read.
    @returns: the results in the order of the document's buttons.
    """
    width, height = canvas_size(document)
    results = []
    for button in document["buttons"]:
        outline = outline_polygon(button)
        polygon = [(point_x * CHECK_SCALE, point_y * CHECK_SCALE) for point_x, point_y in outline]
        mask = inside(polygon, width * CHECK_SCALE, height * CHECK_SCALE)
        edge = near_line(outline + outline[:1], OUTLINE_TOLERANCE, mask.shape)
        layer = renders / LayerState.LIT / images.scaled_name(button["id"], CHECK_SCALE)
        alpha = images.layer_alpha_on_canvas(layer, button["layer"], CHECK_SCALE, canvas_size(document))
        coverage = float((alpha * (mask | edge)).sum() / alpha.sum())
        spill = float(np.count_nonzero(mask & (alpha < OPAQUE)) / np.count_nonzero(mask))
        results.append(OutlineResult(button, coverage, spill, mask, alpha, runs_clockwise(outline)))
    return results


def ring_overlaps(results, document):
    """Return, per button, the pixels of other keys that lie under its focus ring.

    A pixel lies under the ring when its center is within half of `ringWidth`
    of one of the ring's paths, and it belongs to another key when that key's
    rendered alpha there reaches OPAQUE. OK's ring runs on OK itself, which is
    its own key and so never counts.

    @param results: the `OutlineResult` of every button, which hold the keys' alphas.
    @param document: `buttons.json` as read.
    @returns: a list of pixel counts in the order of the buttons.
    """
    keys = np.stack([result.alpha >= OPAQUE for result in results])
    counts = []
    for index, result in enumerate(results):
        others = np.delete(keys, index, axis=0).any(axis=0)
        stroke = np.zeros(others.shape, dtype=bool)
        for path in result.button["ring"]:
            stroke |= near_line(bezier.flatten(path), document["ringWidth"] / 2, others.shape)
        counts.append(int(np.count_nonzero(stroke & others)))
    return counts


def photo_to_canvas(photo_shape, document):
    """Return, for every photo pixel, the row and column of the CHECK_SCALE canvas pixel at the same body point.

    The photo's edges touch the body, so its width spans BODY_WIDTH and its
    height BODY_LENGTH, centered on the body like the canvas.
    """
    photo_height, photo_width = photo_shape
    width, height = canvas_size(document)
    pixels_per_mm = document["pixelsPerMillimeter"] * CHECK_SCALE
    x_mm = (np.arange(photo_width) + 0.5) / photo_width * layout.BODY_WIDTH - layout.BODY_WIDTH / 2
    y_mm = (np.arange(photo_height) + 0.5) / photo_height * layout.BODY_LENGTH - layout.BODY_LENGTH / 2
    columns = np.clip((width * CHECK_SCALE / 2 + x_mm * pixels_per_mm).astype(int), 0, width * CHECK_SCALE - 1)
    rows = np.clip((height * CHECK_SCALE / 2 + y_mm * pixels_per_mm).astype(int), 0, height * CHECK_SCALE - 1)
    return rows, columns


def outline_samples_mm(button, document):
    """Return points every SAMPLE_SPACING_MM along a button's outline and the unit normal of the outline there.

    @returns: two arrays of shape (n, 2), the points in model millimeters with y pointing down, and the normals,
        which point outward, because every outline runs clockwise on screen.
    """
    pixels_per_mm = document["pixelsPerMillimeter"]
    width, height = canvas_size(document)
    polygon = [
        ((point_x - width / 2) / pixels_per_mm, (point_y - height / 2) / pixels_per_mm)
        for point_x, point_y in outline_polygon(button)
    ]
    samples, normals = [], []
    for index, start in enumerate(polygon):
        end = polygon[(index + 1) % len(polygon)]
        length = float(np.hypot(end[0] - start[0], end[1] - start[1]))
        steps = max(1, int(length / SAMPLE_SPACING_MM))
        normal = ((end[1] - start[1]) / length, -(end[0] - start[0]) / length)
        for step in range(steps):
            samples.append(
                (start[0] + (end[0] - start[0]) * step / steps, start[1] + (end[1] - start[1]) * step / steps)
            )
            normals.append(normal)
    return np.asarray(samples), np.asarray(normals)


def outer_samples(sampled):
    """Return, per key, the samples and normals that do not lie on another key's outline.

    Keys cut from one cap, such as a rocker's halves, meet along a line that
    is not an edge in the photo, so those samples are left out.

    @param sampled: per key, the pair of arrays `outline_samples_mm` returns.
    @returns: the same pairs, filtered.
    """
    lines = [(samples, np.roll(samples, -1, axis=0)) for samples, _normals in sampled]
    result = []
    for index, (samples, normals) in enumerate(sampled):
        starts = np.concatenate([line[0] for other, line in enumerate(lines) if other != index])
        ends = np.concatenate([line[1] for other, line in enumerate(lines) if other != index])
        keep = distances_to_segments(samples, starts, ends) > SHARED_EDGE_DISTANCE_MM
        result.append((samples[keep], normals[keep]))
    return result


def normal_offsets(samples, normals, brightness, pixels_per_mm):
    """Return, for every sample, the signed distance along its outward normal to the key's rim in the photo.

    A key and an icon are brighter than the face around them, so the rim is
    where the brightness falls fastest going outward. The search covers
    EDGE_SEARCH_MM on either side of the sample.

    @param samples: points in model millimeters with y pointing down.
    @param normals: the outward unit normals at the samples.
    @param brightness: the photo's mean brightness from 0 to 1.
    @param pixels_per_mm: photo pixels per millimeter as (x, y).
    @returns: the offsets in millimeters, positive outward, and a boolean array that is false where the brightness
        falls by less than PHOTO_EDGE_STRENGTH per photo pixel everywhere on the search line.
    """
    height, width = brightness.shape
    steps = np.arange(-EDGE_SEARCH_MM, EDGE_SEARCH_MM + EDGE_SEARCH_STEP_MM / 2, EDGE_SEARCH_STEP_MM)
    offsets, found = [], []
    for point, normal in zip(samples, normals, strict=True):
        line = point + steps[:, None] * normal
        columns = np.clip((line[:, 0] * pixels_per_mm[0] + width / 2).astype(int), 0, width - 1)
        rows = np.clip((line[:, 1] * pixels_per_mm[1] + height / 2).astype(int), 0, height - 1)
        pixel_length = np.hypot(normal[0] * pixels_per_mm[0], normal[1] * pixels_per_mm[1]) * EDGE_SEARCH_STEP_MM
        falloff = np.gradient(brightness[rows, columns]) / pixel_length
        steepest = int(np.argmin(falloff))
        found.append(falloff[steepest] < -PHOTO_EDGE_STRENGTH)
        offsets.append(float(steps[steepest]))
    return np.asarray(offsets), np.asarray(found)


def fitted_shift(offsets, normals):
    """Return the shift (x, y) in millimeters that best explains the offsets along the normals, by least squares.

    An outline that sits a little off its key in the photo shows offsets
    whose components along the normals agree; the shift is that common
    displacement, and what it leaves unexplained is the difference in shape.
    """
    shift, *_rest = np.linalg.lstsq(normals, offsets, rcond=None)
    return shift


def compare_with_photo(photo, base, results, document):
    """Print and return the problems of the comparison of the render and the outlines with the front photo.

    The silhouette match is the intersection over the union of the opaque
    render, display area included, and the photo's body. For every key, the
    outline is sampled along its outer edges, the signed distance from each
    sample along the outline's normal to the key's rim in the photo is
    measured, and the shift that best explains those distances is fitted. The
    shape difference left after that shift and the share of samples where no
    rim was found are printed for judging the match. A key passes when its
    shift stays within REQUIRED_KEY_SHIFT_MM, and the layout passes when the
    shift fitted to all keys together stays within REQUIRED_LAYOUT_SHIFT_MM.
    Shifts are printed with y pointing up, as in the model.
    """
    rows, columns = photo_to_canvas(photo.shape[:2], document)
    brightness = photo[:, :, :COLOR_CHANNELS].mean(axis=2)
    photo_body = brightness < PHOTO_BODY_BELOW
    # The display area is transparent in the render, but it belongs to the body.
    display = document["display"]
    canvas_rows = np.arange(base.shape[0])[:, None] / CHECK_SCALE
    canvas_columns = np.arange(base.shape[1])[None, :] / CHECK_SCALE
    in_display = (
        (canvas_columns >= display["x"])
        & (canvas_columns < display["x"] + display["width"])
        & (canvas_rows >= display["y"])
        & (canvas_rows < display["y"] + display["height"])
    )
    render_body = ((base[:, :, ALPHA_CHANNEL] >= OPAQUE) | in_display)[np.ix_(rows, columns)]
    silhouette = float((photo_body & render_body).sum() / (photo_body | render_body).sum())
    print(f"photo: silhouette match {silhouette:.4f}, required {REQUIRED_SILHOUETTE_MATCH}")
    problems = [] if silhouette >= REQUIRED_SILHOUETTE_MATCH else ["silhouette against the photo"]
    pixels_per_mm = (photo.shape[1] / layout.BODY_WIDTH, photo.shape[0] / layout.BODY_LENGTH)
    buttons = [result.button for result in results]
    sampled = outer_samples([outline_samples_mm(button, document) for button in buttons])
    all_offsets, all_normals = [], []
    for button, (samples, normals) in zip(buttons, sampled, strict=True):
        offsets, found = normal_offsets(samples, normals, brightness, pixels_per_mm)
        shift = fitted_shift(offsets[found], normals[found])
        residual = float(np.median(np.abs(offsets[found] - normals[found] @ shift)))
        all_offsets.append(offsets[found])
        all_normals.append(normals[found])
        print(
            f"  {button['id']:<12} against the photo: shift ({shift[0]:+.2f}, {-shift[1]:+.2f}) mm, "
            f"shape difference {residual:.2f} mm, samples without a rim {1 - float(found.mean()):.0%}"
        )
        if np.hypot(*shift) > REQUIRED_KEY_SHIFT_MM:
            problems.append(f"{button['id']} against the photo")
    shift = fitted_shift(np.concatenate(all_offsets), np.concatenate(all_normals))
    print(
        f"photo: shift of all keys together ({shift[0]:+.2f}, {-shift[1]:+.2f}) mm, required at most "
        f"{REQUIRED_LAYOUT_SHIFT_MM:.2f} mm; shift of one key required at most {REQUIRED_KEY_SHIFT_MM:.2f} mm"
    )
    if np.hypot(*shift) > REQUIRED_LAYOUT_SHIFT_MM:
        problems.append("layout shift against the photo")
    return problems


def draw_lines(rgb, polygons):
    """Draw every polygon as a closed line of OVERLAY_LINE into an RGB image, in place."""
    height, width = rgb.shape[:2]
    for polygon in polygons:
        for index, start in enumerate(polygon):
            end = polygon[(index + 1) % len(polygon)]
            steps = int(max(abs(end[0] - start[0]), abs(end[1] - start[1])) * LINE_STEPS_PER_PIXEL) + 1
            for step in range(steps + 1):
                column = int(start[0] + (end[0] - start[0]) * step / steps)
                row = int(start[1] + (end[1] - start[1]) * step / steps)
                if 0 <= column < width and 0 <= row < height:
                    rgb[row, column] = OVERLAY_LINE


def draw_overlay(base, document, photo, path):
    """Write the overlay: the base render over a dark background, or half transparent over the photo, with outlines.

    Over the photo the image has the photo's size, and the outlines are
    scaled into its pixels.
    """
    scale = CHECK_SCALE
    polygons = [
        [(point_x * scale, point_y * scale) for point_x, point_y in outline_polygon(button)]
        for button in document["buttons"]
    ]
    color = slice(COLOR_CHANNELS)
    alpha_channel = slice(ALPHA_CHANNEL, ALPHA_CHANNEL + 1)
    if photo is None:
        alpha = base[:, :, alpha_channel]
        rgb = base[:, :, color] * alpha + np.array(OVERLAY_BACKGROUND) * (1 - alpha)
    else:
        rows, columns = photo_to_canvas(photo.shape[:2], document)
        sampled = base[np.ix_(rows, columns)]
        alpha = sampled[:, :, alpha_channel] * OVERLAY_RENDER_OPACITY
        rgb = sampled[:, :, color] * alpha + photo[:, :, color] * (1 - alpha)
        width, height = canvas_size(document)
        pixels_per_mm = document["pixelsPerMillimeter"] * scale
        to_photo_x = photo.shape[1] / layout.BODY_WIDTH / pixels_per_mm
        to_photo_y = photo.shape[0] / layout.BODY_LENGTH / pixels_per_mm
        polygons = [
            [
                (
                    (point_x - width * scale / 2) * to_photo_x + photo.shape[1] / 2,
                    (point_y - height * scale / 2) * to_photo_y + photo.shape[0] / 2,
                )
                for point_x, point_y in polygon
            ]
            for polygon in polygons
        ]
    draw_lines(rgb, polygons)
    images.save_rgba(path, np.dstack([rgb, np.ones(rgb.shape[:2])]))


def main():
    """Run every check, print the report and write the overlay."""
    renders, overlay, photo_path = arguments()
    document = json.loads((renders / pipeline.BUTTONS_FILE).read_text())
    base = images.load_rgba(renders / images.scaled_name(pipeline.BASE_IMAGE, CHECK_SCALE))
    failures = []

    problems = check_images(renders, document)
    print(f"images: scales {document['scales']}, problems {problems}")
    failures.extend(problems)

    size = renders_size(renders)
    print(f"renders: {size / 1024 / 1024:.1f} MiB, budget {RENDERS_BUDGET / 1024 / 1024:.0f} MiB")
    if size > RENDERS_BUDGET:
        failures.append("renders size")

    width, length = measure_body(base[:, :, ALPHA_CHANNEL], document)
    print(
        f"body: {width:.2f} x {length:.2f} mm, official {layout.BODY_WIDTH} x {layout.BODY_LENGTH} mm, "
        f"deviation {width / layout.BODY_WIDTH - 1:+.2%} / {length / layout.BODY_LENGTH - 1:+.2%}"
    )
    if abs(width / layout.BODY_WIDTH - 1) > SIZE_TOLERANCE or abs(length / layout.BODY_LENGTH - 1) > SIZE_TOLERANCE:
        failures.append("body size")

    expected = [key.id for key in layout.keys()]
    ids = [button["id"] for button in document["buttons"]]
    missing = sorted(set(expected) - set(ids))
    extra = sorted(set(ids) - set(expected))
    doubled = sorted({key_id for key_id in ids if ids.count(key_id) > 1})
    print(
        f"keys: {len(expected)} in the layout, {len(ids)} outlined, missing {missing}, not in the layout {extra}, "
        f"outlined twice {doubled}"
    )
    if missing or extra or doubled:
        failures.append("key ids")

    results = check_outlines(renders, document)
    overlaps = ring_overlaps(results, document)
    for result, overlap_count in zip(results, overlaps, strict=True):
        key_id = result.button["id"]
        print(
            f"  {key_id:<12} curves {len(result.button['outline']['curves']):>3}  coverage {result.coverage:.4f}  "
            f"outside the key {result.spill:.4f}  clockwise {result.clockwise}  "
            f"pixels of other keys under the ring {overlap_count}"
        )
        if result.coverage < REQUIRED_COVERAGE:
            failures.append(f"coverage of {key_id}")
        if not result.clockwise:
            failures.append(f"direction of the outline of {key_id}")
        if overlap_count:
            failures.append(f"ring of {key_id} over another key")
    overlap = int(np.count_nonzero(sum(result.mask.astype(int) for result in results) > 1))
    print(
        f"outlines: {len(results)}, lowest coverage {min(result.coverage for result in results):.4f}, "
        f"pixels inside two outlines {overlap}, "
        f"coverage tolerance {OUTLINE_TOLERANCE} px, ring gap {document['ringGap']} px"
    )
    if OUTLINE_TOLERANCE >= document["ringGap"]:
        failures.append("coverage tolerance reaches the ring gap")
    if overlap:
        failures.append("overlapping outlines")

    photo = images.load_rgba(photo_path) if photo_path else None
    if photo is not None:
        failures.extend(compare_with_photo(photo, base, results, document))
    draw_overlay(base, document, photo, overlay)
    print("failed: " + ", ".join(failures) if failures else "all checks passed")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
