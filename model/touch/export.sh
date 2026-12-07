#!/bin/sh
# Builds the Touch model, renders every image into renders/ and writes renders/buttons.json.
# Needs python3, forma (https://github.com/wrong-nebula/forma), blender and uv (https://docs.astral.sh/uv/) on the PATH.
# With --base-only it renders build/preview/base@2x.png alone, to judge the lighting.
# With --paths-only it renders nothing and writes the key outlines and focus rings into renders/buttons.json again.
set -eu
cd "$(dirname "$0")"

BUILD=build
OUTPUT=renders

paths() {
  uv run --quiet --no-project --with shapely==2.2.0 python keypaths.py "$OUTPUT"
}

case "${1:-}" in
  --paths-only) paths; exit ;;
  --base-only) OUTPUT="$BUILD/preview" ;;
  *) rm -rf "$OUTPUT" ;;
esac
python3 generate.py "$BUILD"
forma eval --strict --critique --scene "$BUILD/touch.forma" --out "$BUILD/touch.glb" > "$BUILD/forma.log"
blender --background --factory-startup --python-exit-code 1 --python render.py -- \
  "$BUILD/touch.glb" "$BUILD/keys.json" "$OUTPUT" "$@" > "$BUILD/blender.log" 2>&1
if [ "${1:-}" != --base-only ]; then
  paths
fi
