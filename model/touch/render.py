"""Render the Touch from straight above and write the key outline JSON.

Usage:
    blender --background --factory-startup --python render.py -- \\
        <touch.glb> <keys.json> <output directory> [--base-only | --outlines-only]

The script builds no geometry. It imports the scene Forma exported, adds the
camera and the lights, and renders into the output directory:

- `base.png` and its @2x, @3x and @5x variants, the whole remote with the display area transparent,
- `lit/<id>.png` and `pressed/<id>.png` with the same variants for every key, each cropped to the key's layer
  rectangle,
- `buttons.json`, the display area and the outline and layer rectangle of every key in @1x pixels.

With `--base-only` it renders `base@2x.png` alone, which is enough to judge the lighting. With
`--outlines-only` it renders nothing and writes `buttons.json` again from the layers in the output directory.
"""

import json
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))

import images  # noqa: E402
import outline  # noqa: E402
import pipeline  # noqa: E402
from pipeline import LayerState  # noqa: E402

#: Width of the @1x canvas in pixels. The canvas is centered on the body and leaves 2 mm beside it, so the soft edge
#: of the render stays inside.
IMAGE_WIDTH = 180
#: Height of the @1x canvas in pixels. It leaves 2 mm beyond either end of the body.
IMAGE_HEIGHT = 576
#: Pixels per millimeter of the @1x canvas.
PIXELS_PER_MM = 3
#: The scales every image exists in. @5x is 900 x 2880 pixels, enough to draw the remote 1440 points high on a screen
#: with two pixels per point. The smaller scales spare the app from shrinking the @5x image far.
SCALES = (1, 2, 3, 5)
#: Mode that renders `base@2x.png` alone into the output directory.
BASE_ONLY = "--base-only"
#: Mode that renders nothing and traces the outlines again from the layers already in the output directory.
OUTLINES_ONLY = "--outlines-only"
#: The scale BASE_ONLY renders.
PREVIEW_SCALE = 2
#: The outlines are traced on the layers of this scale and given in @1x pixels.
OUTLINE_SCALE = 2
#: Largest distance in pixels of OUTLINE_SCALE between a traced outline and its simplified polygon.
OUTLINE_TOLERANCE = 0.5
#: Extra @1x pixels around a key's bounds in its layer rectangle, which hold the key's soft edge.
LAYER_MARGIN = 2
#: The compression Blender writes PNG files with, from 0 to 100; 100 gives the smallest files with the same pixels.
PNG_COMPRESSION = 100
#: Fraction of a pixel by which every render border edge moves past its pixel edge, so Blender's rounding of the
#: border to whole pixels cannot shift it.
BORDER_NUDGE = 0.25

#: Cycles samples per pixel. A fixed sample count and SEED make every run produce the same pixels.
SAMPLES = 256
#: Cycles' random seed, fixed so every run produces the same pixels.
SEED = 7
#: Width in pixels of the filter that spreads each sample over the pixels around it. Cycles' default is 1.5; 1.0
#: spreads an edge over fewer pixels and still smooths it, which keeps the thin label strokes sharp.
PIXEL_FILTER_WIDTH = 1.0
#: Height of the camera above the origin, in meters. It only has to clear the model.
CAMERA_HEIGHT = 0.1
#: Distance from the camera where it starts to see, in meters, a hundredth of CAMERA_HEIGHT.
CAMERA_CLIP_START = 0.001
#: Distance from the camera where it stops seeing, in meters, twice CAMERA_HEIGHT, well past the model.
CAMERA_CLIP_END = 0.2

#: Color of the dim gray world around the remote, as linear RGBA.
WORLD_COLOR = (0.03, 0.03, 0.032, 1.0)
#: The soft lights, each a location in meters and an energy in watts, tuned so the top face, the keys and the grip come
#: out as bright as in the front view. They stand at 45 degrees on the diagonals, like the soft boxes of a product shot.
#: Every side of a key gets light, so a key casts only a faint shadow on the face. The strongest comes from the upper
#: left and gives the keys their shading. Each disk stays more than 20 degrees away from straight up, because the glossy
#: face would otherwise mirror it into the camera wherever its smoothed normals tilt by a few degrees.
SOFT_LIGHTS = (
    ((-0.23, 0.23, 0.33), 1.7),
    ((0.23, -0.23, 0.33), 1.2),
    ((0.23, 0.23, 0.33), 0.72),
    ((-0.23, -0.23, 0.33), 0.72),
)
#: Diameter of each soft light's disk, in meters.
SOFT_LIGHT_SIZE = 0.35
#: Lights that only show in reflections and cast no shadow, each a location in meters and an energy in watts. The
#: first one stands high above the top end: the satin key caps reflect it more where they face the top end, which shows
#: the dip of the rockers as in the front view. Its center stands 40 degrees and its rim 15 degrees away from straight
#: up, outside the narrow reflection of the glossy face. The second, lower above the top end, draws the bright line
#: along the upper edge of every key. The others stand below the horizon around the remote, like the white ground of a
#: product shot, and draw the thin bright line along the outer rim of the body.
RIM_LIGHTS = (
    ((0.0, 0.27, 0.32), 1.2),
    ((0.0, 0.36, 0.17), 2.0),
    ((0.0, 0.38, -0.12), 0.6),
    ((0.38, 0.0, -0.12), 0.4),
    ((-0.38, 0.0, -0.12), 0.4),
    ((0.0, -0.38, -0.12), 0.2),
)
#: Diameter of each rim light's disk apart from the first, in meters.
RIM_LIGHT_SIZE = 0.15
#: Size of the first, high rim light. It is large, so the caps mirror a wide area of it and their brightness follows
#: the few degrees a rocker top tilts, not the smaller tilts that smoothing leaves on a flat cap.
HIGH_RIM_LIGHT_SIZE = 0.4

#: glTF scenes are sized in meters.
METERS_PER_MM = 0.001

#: Emission strength of a lit key's label, which glows in its own color.
LIT_LABEL_EMISSION = 2.5
#: Emission strength of a lit key's cap, which glows faintly white.
LIT_CAP_EMISSION = 0.06
#: Emission color of a lit key's cap, white as linear RGBA.
LIT_CAP_COLOR = (1.0, 1.0, 1.0, 1.0)
#: Pressed state: the cap and its label go down by the key's travel and darken by this factor.
PRESSED_DARKEN = 0.62

#: The part that is cut out of every image, because the app draws the screen there.
DISPLAY_PART = "display"
#: Decimals of the display rectangle in `buttons.json`, a thousandth of an @1x pixel.
DISPLAY_RECT_DECIMALS = 3
#: Number of the arguments that every run needs: the glb, the key list and the output directory. A mode may follow.
REQUIRED_ARGUMENTS = 3


def arguments():
    """Return the glb path, the key list path, the output directory and the mode, None for a full run."""
    args = pipeline.script_arguments()
    mode = args[REQUIRED_ARGUMENTS] if len(args) > REQUIRED_ARGUMENTS else None
    return Path(args[0]), Path(args[1]), Path(args[2]), mode


def reset_scene():
    """Start from an empty scene with factory settings and return it."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    return bpy.context.scene


def configure_render(scene):
    """Set up Cycles on the CPU, the transparent film, the neutral color transform and the PNG output."""
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = SAMPLES
    scene.cycles.seed = SEED
    scene.cycles.use_animated_seed = False
    scene.cycles.use_adaptive_sampling = False
    scene.cycles.use_denoising = True
    scene.cycles.denoiser = "OPENIMAGEDENOISE"
    scene.cycles.filter_width = PIXEL_FILTER_WIDTH
    scene.render.film_transparent = True
    scene.render.resolution_percentage = 100
    scene.render.pixel_aspect_x = 1
    scene.render.pixel_aspect_y = 1
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    scene.view_settings.exposure = 0.0
    scene.view_settings.gamma = 1.0
    settings = scene.render.image_settings
    settings.file_format = "PNG"
    settings.color_mode = "RGBA"
    settings.color_depth = "8"
    settings.compression = PNG_COMPRESSION
    # Stamped metadata such as the render date would make every run differ.
    for name in dir(scene.render):
        if name.startswith("use_stamp"):
            setattr(scene.render, name, False)


def add_camera(scene):
    """Add an orthographic camera that looks straight down at the body center and frames the canvas."""
    data = bpy.data.cameras.new("camera")
    data.type = "ORTHO"
    data.sensor_fit = "VERTICAL"
    data.ortho_scale = IMAGE_HEIGHT / PIXELS_PER_MM * METERS_PER_MM
    data.clip_start = CAMERA_CLIP_START
    data.clip_end = CAMERA_CLIP_END
    camera = bpy.data.objects.new("camera", data)
    camera.location = (0.0, 0.0, CAMERA_HEIGHT)
    scene.collection.objects.link(camera)
    scene.camera = camera


def add_area_light(scene, name, location, size, energy):
    """Add a round area light at `location` that points at the body center, and return its object."""
    data = bpy.data.lights.new(name, "AREA")
    data.shape = "DISK"
    data.size = size
    data.energy = energy
    light = bpy.data.objects.new(name, data)
    light.location = location
    light.rotation_euler = (-Vector(location)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(light)
    return light


def add_lighting(scene):
    """Add a dim gray world, the soft lights, and the rim lights, which Cycles uses for glossy reflections only."""
    world = bpy.data.worlds.new("world")
    background = world.node_tree.nodes["Background"]
    background.inputs["Color"].default_value = WORLD_COLOR
    background.inputs["Strength"].default_value = 1.0
    scene.world = world
    for index, (location, energy) in enumerate(SOFT_LIGHTS):
        add_area_light(scene, f"soft_light_{index}", location, SOFT_LIGHT_SIZE, energy)
    for index, (location, energy) in enumerate(RIM_LIGHTS):
        size = HIGH_RIM_LIGHT_SIZE if index == 0 else RIM_LIGHT_SIZE
        light = add_area_light(scene, f"rim_light_{index}", location, size, energy)
        light.visible_diffuse = False
        light.visible_transmission = False
        light.visible_volume_scatter = False


def import_model(path):
    """Import the glb and return its mesh objects by name."""
    bpy.ops.import_scene.gltf(filepath=str(path))
    return {obj.name: obj for obj in bpy.context.scene.objects if obj.type == "MESH"}


def to_pixels(point_m, scale):
    """Return the image position of a world point given in meters, at the given scale."""
    pixels_per_m = PIXELS_PER_MM * scale / METERS_PER_MM
    return (IMAGE_WIDTH * scale / 2 + point_m[0] * pixels_per_m, IMAGE_HEIGHT * scale / 2 - point_m[1] * pixels_per_m)


def pixel_bounds(objects, scale):
    """Return the image rectangle (x0, y0, x1, y1) that holds the given objects, at the given scale."""
    points = [to_pixels(obj.matrix_world @ Vector(corner), scale) for obj in objects for corner in obj.bound_box]
    xs = [point[0] for point in points]
    ys = [point[1] for point in points]
    return min(xs), min(ys), max(xs), max(ys)


def layer_rect(objects):
    """Return the layer rectangle of a key as `{x, y, width, height}` in @1x pixels.

    It is the key's bounds widened by LAYER_MARGIN on every side, out to whole
    @1x pixels and kept inside the canvas. Whole @1x pixels land on whole
    pixels at every scale, so every scale of a layer covers the same area.
    """
    x0, y0, x1, y1 = pixel_bounds(objects, 1)
    left = max(0, math.floor(x0) - LAYER_MARGIN)
    top = max(0, math.floor(y0) - LAYER_MARGIN)
    right = min(IMAGE_WIDTH, math.ceil(x1) + LAYER_MARGIN)
    bottom = min(IMAGE_HEIGHT, math.ceil(y1) + LAYER_MARGIN)
    return {"x": left, "y": top, "width": right - left, "height": bottom - top}


def render(scene, path, scale, rect=None):
    """Render the scene to `path` at a scale; with `rect`, only that @1x rectangle is rendered and written.

    Blender places the render border in fractions of the image counted from
    the bottom. Every border edge moves BORDER_NUDGE past its pixel edge, away
    from the origin, so the border lands on the intended pixel whether Blender
    rounds or truncates. A written layer of another size raises.
    """
    scene.render.resolution_x = IMAGE_WIDTH * scale
    scene.render.resolution_y = IMAGE_HEIGHT * scale
    width, height = IMAGE_WIDTH * scale, IMAGE_HEIGHT * scale
    scene.render.use_border = rect is not None
    scene.render.use_crop_to_border = rect is not None
    if rect:
        left, top = rect["x"] * scale, rect["y"] * scale
        right, bottom = left + rect["width"] * scale, top + rect["height"] * scale
        scene.render.border_min_x = (left + BORDER_NUDGE) / width
        scene.render.border_max_x = (right + BORDER_NUDGE) / width
        scene.render.border_min_y = (height - bottom + BORDER_NUDGE) / height
        scene.render.border_max_y = (height - top + BORDER_NUDGE) / height
    path.parent.mkdir(parents=True, exist_ok=True)
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)
    images.strip_text_chunks(path)
    if rect:
        expected = (rect["width"] * scale, rect["height"] * scale)
        if images.png_size(path) != expected:
            raise RuntimeError(f"{path} is {images.png_size(path)} pixels, expected {expected}")


def layer_path(output, state, key_id, scale):
    """Return the file of a key's layer in a state and at a scale."""
    return output / state / images.scaled_name(key_id, scale)


def principled(material):
    """Return the Principled BSDF node of a material."""
    return next(node for node in material.node_tree.nodes if node.type == "BSDF_PRINCIPLED")


class KeyState:
    """Puts the objects of one key into the lit or pressed look, and back.

    The objects share their materials with other keys, so a changed look
    works on private copies that `restore` removes again.
    """

    def __init__(self, objects, cap, travel):
        """Remember the key's objects, its cap object (None for a printed key) and its travel in millimeters."""
        #: The key's objects, cap and labels.
        self.objects = objects
        #: The cap object, which glows white when lit; None for a printed key, which has only labels.
        self.cap = cap
        #: Distance the key moves down when pressed, in millimeters.
        self.travel = travel
        #: The original slot link, material and location of every changed object, by object name.
        self.originals = {}

    def private_shader(self, obj):
        """Give the object a private copy of its material and return the copy's shader node.

        Forma's export shares one mesh between equal parts, such as the two
        bars of the pause icon, and a material slot belongs to the mesh by
        default. Linking the slot to the object keeps the copy on this object.
        """
        slot = obj.material_slots[0]
        self.originals[obj.name] = (slot.link, slot.material, obj.location.copy())
        copy = slot.material.copy()
        slot.link = "OBJECT"
        slot.material = copy
        return principled(copy)

    def apply(self, state):
        """Change the key's objects to a `LayerState`."""
        for obj in self.objects:
            shader = self.private_shader(obj)
            base = shader.inputs["Base Color"].default_value
            if state is LayerState.LIT:
                is_cap = obj is self.cap
                shader.inputs["Emission Color"].default_value = LIT_CAP_COLOR if is_cap else tuple(base)
                shader.inputs["Emission Strength"].default_value = LIT_CAP_EMISSION if is_cap else LIT_LABEL_EMISSION
            else:
                shader.inputs["Base Color"].default_value = (
                    base[0] * PRESSED_DARKEN,
                    base[1] * PRESSED_DARKEN,
                    base[2] * PRESSED_DARKEN,
                    base[3],
                )
                obj.location.z -= self.travel * METERS_PER_MM

    def restore(self):
        """Put the original materials and positions back and remove the copies."""
        for obj in self.objects:
            link, material, location = self.originals.pop(obj.name)
            slot = obj.material_slots[0]
            copy = slot.material
            slot.material = None
            slot.link = link
            slot.material = material
            obj.location = location
            bpy.data.materials.remove(copy)


def display_rect(objects):
    """Return the display area as an @1x pixel rectangle `{x, y, width, height}`."""
    x0, y0, x1, y1 = pixel_bounds([objects[DISPLAY_PART]], 1)
    return {
        "x": round(x0, DISPLAY_RECT_DECIMALS),
        "y": round(y0, DISPLAY_RECT_DECIMALS),
        "width": round(x1 - x0, DISPLAY_RECT_DECIMALS),
        "height": round(y1 - y0, DISPLAY_RECT_DECIMALS),
    }


def render_layers(scene, objects, key_list, output):
    """Render the lit and pressed layers of every key and return the layer rectangles in key list order.

    While a key renders, every other object is a holdout, so the layer holds
    only the key's own pixels.
    """
    rects = []
    for key in key_list:
        key_objects = [objects[name] for name in key["parts"]]
        others = [obj for name, obj in objects.items() if name not in key["parts"]]
        for obj in others:
            obj.is_holdout = True
        rect = layer_rect(key_objects)
        rects.append(rect)
        state = KeyState(key_objects, objects[key["cap"]] if key["cap"] else None, key["travel"])
        for state_name in LayerState:
            state.apply(state_name)
            for scale in SCALES:
                render(scene, layer_path(output, state_name, key["id"], scale), scale, rect)
            state.restore()
        for obj in others:
            obj.is_holdout = obj.name == DISPLAY_PART
    return rects


def key_outlines(output, key_list, rects):
    """Trace every key's outline on its lit layer at OUTLINE_SCALE and return the outlines in @1x pixels.

    A printed key, which has no cap, gets the convex hull of its icon, so the
    outline is one solid target rather than the shape of a thin icon.
    """
    canvas = (IMAGE_WIDTH, IMAGE_HEIGHT)
    alphas = [
        images.layer_alpha_on_canvas(
            layer_path(output, LayerState.LIT, key["id"], OUTLINE_SCALE), rect, OUTLINE_SCALE, canvas
        )
        for key, rect in zip(key_list, rects, strict=True)
    ]
    result = []
    for key, mask in zip(key_list, outline.exclusive_masks(alphas), strict=True):
        if key["cap"] is None:
            polygon = outline.hull(mask)
        else:
            polygon, extra_loops = outline.trace(mask, OUTLINE_TOLERANCE)
            if extra_loops:
                print(f"note: {key['id']} renders with {extra_loops} further loops; the outline follows the largest")
        result.append([[point[0] / OUTLINE_SCALE, point[1] / OUTLINE_SCALE] for point in polygon])
    return result


def main():
    """Render every image and write the outline JSON, or only the preview, or only the outlines."""
    glb, keys_json, output, mode = arguments()
    key_list = json.loads(keys_json.read_text())
    scene = reset_scene()
    configure_render(scene)
    objects = import_model(glb)
    add_camera(scene)
    add_lighting(scene)
    objects[DISPLAY_PART].is_holdout = True

    if mode == BASE_ONLY:
        render(scene, output / images.scaled_name(pipeline.BASE_IMAGE, PREVIEW_SCALE), PREVIEW_SCALE)
        return
    if mode == OUTLINES_ONLY:
        rects = [layer_rect([objects[name] for name in key["parts"]]) for key in key_list]
    else:
        for scale in SCALES:
            render(scene, output / images.scaled_name(pipeline.BASE_IMAGE, scale), scale)
        rects = render_layers(scene, objects, key_list, output)
    outlines = key_outlines(output, key_list, rects)
    document = {
        "imageSize": {"width": IMAGE_WIDTH, "height": IMAGE_HEIGHT},
        "scales": list(SCALES),
        "pixelsPerMillimeter": PIXELS_PER_MM,
        "display": display_rect(objects),
        "buttons": [
            {"id": key["id"], "layer": rect, "outline": polygon}
            for key, rect, polygon in zip(key_list, rects, outlines, strict=True)
        ],
    }
    (output / pipeline.BUTTONS_FILE).write_text(json.dumps(document, indent=2) + "\n")


if __name__ == "__main__":
    main()
