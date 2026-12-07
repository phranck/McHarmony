#!/bin/sh
# Builds the Touch model and renders every image and the outline JSON into renders/.
# Needs python3, forma (https://github.com/wrong-nebula/forma) and blender on the PATH.
# With --base-only it renders build/preview/base@2x.png alone, to judge the lighting.
# With --outlines-only it renders nothing and writes renders/buttons.json again from the layers in renders/.
set -eu
cd "$(dirname "$0")"

BUILD=build
OUTPUT=renders

python3 generate.py "$BUILD"
forma eval --strict --critique --scene "$BUILD/touch.forma" --out "$BUILD/touch.glb" > "$BUILD/forma.log"
case "${1:-}" in
  --base-only) OUTPUT="$BUILD/preview" ;;
  --outlines-only) ;;
  *) rm -rf "$OUTPUT" ;;
esac
blender --background --factory-startup --python-exit-code 1 --python render.py -- \
  "$BUILD/touch.glb" "$BUILD/keys.json" "$OUTPUT" "$@" > "$BUILD/blender.log" 2>&1
