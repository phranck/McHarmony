"""Write the README's hero image from the base render.

Run it inside Blender, after `export.sh` has written `renders/`:

    blender --background --factory-startup --python hero.py -- renders/base@5x.png ../../docs/images/hero.png

The Touch lies on its side with its top end to the right, so its labels read from top to bottom, on a dark
gradient. The image has rounded
corners with transparency outside them, because GitHub drops any corner radius set in a README's
markup.
"""

import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

import images  # noqa: E402

#: Width of the hero image in pixels.
HERO_WIDTH = 1600
#: Height of the hero image in pixels.
HERO_HEIGHT = 640
#: The factor the @5x base render shrinks by. 2 makes the 2880 pixel long Touch 1440 pixels long, which leaves 80
#: pixels of background at either end of the hero.
SHRINK = 2
#: Color of the background's top edge, as RGB from 0 to 1.
BACKGROUND_TOP = (0.165, 0.169, 0.188)
#: Color of the background's bottom edge, as RGB from 0 to 1.
BACKGROUND_BOTTOM = (0.094, 0.098, 0.110)
#: Corner radius in pixels. The README shows the image 860 pixels wide, so 45 pixels in the file become a corner of
#: 24 points on screen.
CORNER_RADIUS = 45
#: Quarter turns counterclockwise that lay the Touch on its side. -1 turns it clockwise, so its top end points to the
#: right and its labels read from top to bottom.
QUARTER_TURNS = -1


def arguments():
    """Return the base render and the hero file from the arguments after `--`."""
    args = sys.argv[sys.argv.index("--") + 1 :]
    return Path(args[0]), Path(args[1])


def shrunk(pixels, factor):
    """Return straight RGBA pixels shrunk by a whole factor, each output pixel the mean of a block.

    @param pixels: straight RGBA array whose height and width are multiples of `factor`.
    @param factor: the side of the square block that becomes one pixel.
    @returns: the straight RGBA array. Colors are averaged weighted by alpha, so a transparent pixel adds no color
        to the edge.
    """
    height, width = pixels.shape[0] // factor, pixels.shape[1] // factor
    blocks = pixels.reshape(height, factor, width, factor, images.RGBA_CHANNELS)
    alpha = blocks[..., 3:].mean(axis=(1, 3))
    color = (blocks[..., :3] * blocks[..., 3:]).mean(axis=(1, 3))
    return np.concatenate([np.divide(color, alpha, out=np.zeros_like(color), where=alpha > 0), alpha], axis=-1)


def background():
    """Return the opaque background: a vertical gradient from `BACKGROUND_TOP` to `BACKGROUND_BOTTOM`."""
    ramp = np.linspace(0.0, 1.0, HERO_HEIGHT)[:, None, None]
    top, bottom = np.array(BACKGROUND_TOP), np.array(BACKGROUND_BOTTOM)
    rgb = np.broadcast_to(top + (bottom - top) * ramp, (HERO_HEIGHT, HERO_WIDTH, 3))
    return np.concatenate([rgb, np.ones((HERO_HEIGHT, HERO_WIDTH, 1))], axis=-1)


def placed_over(back, front):
    """Return `front` laid centered over the opaque `back`.

    @param back: opaque RGBA array of the hero's size.
    @param front: straight RGBA array no larger than `back`.
    @returns: the opaque composite.
    """
    result = back.copy()
    top = (back.shape[0] - front.shape[0]) // 2
    left = (back.shape[1] - front.shape[1]) // 2
    region = result[top : top + front.shape[0], left : left + front.shape[1]]
    alpha = front[..., 3:]
    region[..., :3] = front[..., :3] * alpha + region[..., :3] * (1 - alpha)
    return result


def corner_mask():
    """Return the coverage of the rounded rectangle: 1 inside, 0 outside, and the covered share at the arc.

    Each pixel's coverage is its center's distance inside the arc, clipped to one pixel, which keeps the arc smooth.
    """
    rows = np.arange(HERO_HEIGHT)[:, None] + 0.5
    columns = np.arange(HERO_WIDTH)[None, :] + 0.5
    dx = np.maximum(np.maximum(CORNER_RADIUS - columns, columns - (HERO_WIDTH - CORNER_RADIUS)), 0)
    dy = np.maximum(np.maximum(CORNER_RADIUS - rows, rows - (HERO_HEIGHT - CORNER_RADIUS)), 0)
    return np.clip(CORNER_RADIUS - np.hypot(dx, dy) + 0.5, 0.0, 1.0)


def main():
    """Read the base render, compose the hero and write it without text chunks."""
    base_path, hero_path = arguments()
    touch = shrunk(np.rot90(images.load_rgba(base_path), QUARTER_TURNS), SHRINK)
    hero = placed_over(background(), touch)
    hero[..., 3] = corner_mask()
    hero_path.parent.mkdir(parents=True, exist_ok=True)
    images.save_rgba(hero_path, hero)
    images.strip_text_chunks(hero_path)
    print(f"{hero_path}: {HERO_WIDTH} x {HERO_HEIGHT}")


main()
