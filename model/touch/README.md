# Harmony Touch model and renders

This folder holds the 3D model of the Logitech Harmony Touch and everything McHarmony's remote view needs from it: a photorealistic image of the remote seen from straight above, a lit and a pressed layer for every key, and the outline of every key.

## Producing the files

```bash
./export.sh
```

The script needs `python3`, [Forma](https://github.com/wrong-nebula/forma) and `blender` on the `PATH`. It runs in four steps.

1. `generate.py` turns `layout.py` and `glyphs.py` into the Forma model `build/touch.forma` and the key list `build/keys.json`.
2. Forma checks every part for watertightness and exports the scene as `build/touch.glb`.
3. `render.py` imports that scene into Blender, adds camera and lights, and renders everything into `renders/`. It builds no geometry.
4. `render.py` traces each key's outline from its rendered layer and writes `renders/buttons.json`.

`./export.sh --base-only` renders only `build/preview/base@2x.png`, which is enough to judge a change of the lighting or the materials.

`./export.sh --outlines-only` renders nothing. It traces the outlines again from the layers already in `renders/` and writes `renders/buttons.json` anew, which is enough after a change to the tracing.

Cycles renders on the CPU with a fixed seed and a fixed sample count, so running the script again writes the same pixels into every image. To check the result, run:

```bash
blender --background --factory-startup --python verify.py -- renders build/overlay.png
```

It prints the measured body size, how much of each key its outline covers, and whether a key of the layout is missing or doubled. It checks that every image exists in every scale at its size, that the display area of the base image is transparent, that no key reaches the edge of its layer, and that `renders` stays within the budget `RENDERS_BUDGET` in `verify.py` sets. It also writes `build/overlay.png`, the @2x render with every outline drawn on it.

Given a straight front photo of the Touch as a third argument, whose edges touch the body on all four sides, `verify.py` also compares the render with it. It prints how far the silhouettes agree and, for every key, how far its outline lies shifted against the key's rim in the photo, and it fails when one key or all keys together are shifted too far. The overlay then shows the render half transparent over the photo.

## README hero image

`hero.py` writes `docs/images/hero.png`, the image at the top of the repository's README. It lays the @5x base render on its side on a dark background and cuts rounded corners into the file. Run it after `export.sh` whenever the base render changes:

```bash
blender --background --factory-startup --python hero.py -- renders/base@5x.png ../../docs/images/hero.png
```

## Sources

`layout.py` is the only place that holds dimensions, positions and materials. The body has the size Logitech gives. Its outline, the key positions and the label positions come from a straight front view of the Touch, and the size of the display window was measured on the remote. `glyphs.py` holds the stroke font and the icons printed on the keys, and `shapes.py` the plane outlines both are built from.

The app takes its accent color from `layout.py` as well. Its build reads the color of `COLOR_GREEN`, the bar of the green color key, from the line that starts with `COLOR_GREEN = Material(`, so that line keeps its `#rrggbb` string.

The model shows the front of the remote: the glossy top face with its display window, every hard key with its label, the favorite and home icons printed above the display, and the matte grip at the bottom end, which meets the glossy face flush. The play and pause key and the volume and channel rockers dip toward their middle. It does not model the swell of the grip below the remote, which a view from above does not show. The Logitech wordmark is left out.

## Output

All images share one canvas centered on the body. `buttons.json` gives its size at @1x as `imageSize`, its resolution as `pixelsPerMillimeter`, and the scales every image exists in as `scales`. The largest scale lets the app draw the remote far larger than it is and keep it sharp. Everything outside the remote is transparent, and so is the display area.

| File | Content |
|---|---|
| `base.png` and its `@<scale>x` files | The whole remote. |
| `lit/<id>.png` and its `@<scale>x` files | One key lit: its label glows and its cap brightens. |
| `pressed/<id>.png` and its `@<scale>x` files | One key pressed: it moves down by its travel and darkens. |
| `buttons.json` | Display area, key outlines and layer rectangles. |

A layer covers only the rectangle of its key, which `buttons.json` gives as `layer`. The app draws it over the base image at that place. The rectangle lies on whole @1x pixels, so every scale of a layer covers exactly the same area.

`buttons.json` has this form, shown here with one button and two outline points, with every coordinate in @1x pixels from the top left corner:

```json
{
  "imageSize": { "width": 180, "height": 576 },
  "scales": [1, 2, 3, 5],
  "pixelsPerMillimeter": 3,
  "display": { "x": 36.0, "y": 149.25, "width": 108.0, "height": 147.0 },
  "buttons": [
    {
      "id": "ok",
      "layer": { "x": 72, "y": 367, "width": 36, "height": 35 },
      "outline": [[74.5, 382.5], [75.0, 382.5]]
    }
  ]
}
```

`id` names the key and its layer files. `keys()` in `layout.py` defines every key and its id, and `buttons.json` lists them in the same order. The rockers and the tall play and pause key are one cap each, split into an upper and a lower key. `favorite` and `home` are printed on the face, so their layers hold only the icon, which does not move when pressed. The outline encloses every pixel the key paints, its soft edge included, and no two outlines overlap. The app pairs every `id` with the name the remote's configuration gives the key in `crates/mcharmony/src/keys.rs`, so a renamed or added key is named there as well, and the app's tests fail until it is.
