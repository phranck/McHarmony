"""Names that the render, check and hero scripts share, and how they read their arguments.

Blender runs these scripts as `blender ... --python <script> -- <arguments>`, so a script's own arguments are the ones
after `--`.
"""

import sys
from enum import StrEnum

#: Separates Blender's own arguments from the script's.
SCRIPT_ARGUMENTS_SEPARATOR = "--"
#: Name of the base image, the whole remote, before its scale suffix.
BASE_IMAGE = "base"
#: File name of the outline JSON in the renders directory.
BUTTONS_FILE = "buttons.json"


class LayerState(StrEnum):
    """The looks a key has its own layer for. Each value is also the folder of those layers in the renders directory."""

    #: The key lit: its label glows and its cap brightens.
    LIT = "lit"
    #: The key pressed: it moves down by its travel and darkens.
    PRESSED = "pressed"


def script_arguments():
    """Return the arguments Blender passes to the running script.

    @returns: the list of arguments after `SCRIPT_ARGUMENTS_SEPARATOR`.
    """
    return sys.argv[sys.argv.index(SCRIPT_ARGUMENTS_SEPARATOR) + 1 :]
