"""Read and write PNG files as numpy arrays inside Blender.

Arrays hold float RGBA values from 0 to 1 in image order, row 0 at the top.
Blender stores pixels bottom up, so `load_rgba` and `save_rgba` flip the rows.
"""

import struct

import bpy
import numpy as np

#: PNG chunks with text or a time stamp. Cycles writes its render time into them, which differs on every run.
TEXT_CHUNKS = {b"tEXt", b"iTXt", b"zTXt", b"tIME"}
#: Length of the PNG file signature in bytes.
PNG_SIGNATURE_LENGTH = 8
#: Bytes of the length field and of the type field of a chunk.
CHUNK_FIELD_LENGTH = 4
#: Bytes around a chunk's data: length, type and CRC.
CHUNK_OVERHEAD = 12
#: Channels of an RGBA pixel.
RGBA_CHANNELS = 4
#: Channels of the color of an RGBA pixel, red, green and blue. The slice `[..., :COLOR_CHANNELS]` selects them.
COLOR_CHANNELS = 3
#: Index of the alpha channel of an RGBA pixel, after the color channels.
ALPHA_CHANNEL = COLOR_CHANNELS


def load_rgba(path):
    """Return the pixels of an image file as an array of shape (height, width, 4).

    @param path: a PNG or any other format Blender reads, such as WebP.
    @returns: the pixels as stored in the file, without color conversion.
    """
    image = bpy.data.images.load(str(path), check_existing=False)
    width, height = image.size
    pixels = np.empty(width * height * RGBA_CHANNELS, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    bpy.data.images.remove(image)
    return np.flipud(pixels.reshape(height, width, RGBA_CHANNELS))


def save_rgba(path, pixels):
    """Write an array of shape (height, width, 4) as an 8 bit RGBA PNG.

    @param path: the file to write; an existing file is replaced.
    @param pixels: float RGBA values from 0 to 1, row 0 at the top.
    """
    height, width = pixels.shape[:2]
    image = bpy.data.images.new("export", width, height, alpha=True)
    image.alpha_mode = "STRAIGHT"
    image.pixels.foreach_set(np.flipud(pixels).astype(np.float32).ravel())
    image.filepath_raw = str(path)
    image.file_format = "PNG"
    image.save()
    bpy.data.images.remove(image)


def scaled_name(name, scale):
    """Return the file name of image `name` at a scale: `name.png` at 1, `name@<scale>x.png` above."""
    return f"{name}.png" if scale == 1 else f"{name}@{scale}x.png"


def png_size(path):
    """Return the (width, height) of a PNG in pixels, read from its header chunk."""
    start = PNG_SIGNATURE_LENGTH + 2 * CHUNK_FIELD_LENGTH
    return struct.unpack(">II", path.read_bytes()[start : start + 2 * CHUNK_FIELD_LENGTH])


def layer_alpha_on_canvas(path, rect, scale, canvas):
    """Return the alpha of a key layer placed on the whole canvas.

    @param path: the layer PNG, cropped to its rectangle.
    @param rect: the layer rectangle `{x, y, width, height}` in @1x pixels, as `buttons.json` stores it.
    @param scale: the scale of the layer file.
    @param canvas: the @1x canvas size as (width, height).
    @returns: an array of the canvas size at that scale, transparent outside the rectangle.
    """
    alpha = load_rgba(path)[:, :, ALPHA_CHANNEL]
    result = np.zeros((canvas[1] * scale, canvas[0] * scale), dtype=alpha.dtype)
    top, left = rect["y"] * scale, rect["x"] * scale
    result[top : top + alpha.shape[0], left : left + alpha.shape[1]] = alpha
    return result


def strip_text_chunks(path):
    """Rewrite a PNG without its text and time chunks and leave the image data as it is.

    @param path: the PNG; it is rewritten in place.
    """
    data = path.read_bytes()
    kept = [data[:PNG_SIGNATURE_LENGTH]]
    offset = PNG_SIGNATURE_LENGTH
    while offset < len(data):
        (length,) = struct.unpack(">I", data[offset : offset + CHUNK_FIELD_LENGTH])
        end = offset + CHUNK_OVERHEAD + length
        if data[offset + CHUNK_FIELD_LENGTH : offset + 2 * CHUNK_FIELD_LENGTH] not in TEXT_CHUNKS:
            kept.append(data[offset:end])
        offset = end
    path.write_bytes(b"".join(kept))
