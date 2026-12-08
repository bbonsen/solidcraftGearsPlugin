#!/usr/bin/env python3
"""Writes package/plugin.json: one `gear` command whose Type dropdown shows only the selected
type's fields (SolidCraft 0.46+: x-solidcraft-visible-when / x-solidcraft-defaults).

Run from the repository root: python3 tools/make_manifest.py
"""
import json
import pathlib

VERSION = "0.15.0"

TYPES = [
    ("spur", "Spur gear"),
    ("helical", "Helical gear"),
    ("herringbone", "Herringbone gear"),
    ("internal", "Internal gear"),
    ("planetary", "Planetary set"),
    ("rack", "Rack and pinion"),
    ("bevel", "Bevel gear"),
    ("hypoid", "Hypoid gear"),
    ("worm", "Worm"),
    ("worm-wheel", "Worm wheel"),
    ("cycloidal", "Cycloidal gear"),
    ("cycloidal-drive", "Cycloidal drive"),
]
ALL = [t for t, _ in TYPES]
CYLINDRICAL = ["spur", "helical", "herringbone"]
MODDED = CYLINDRICAL + ["rack"]


def only(*types):
    types = list(types)
    return {"field": "type", "eq": types[0]} if len(types) == 1 else {"field": "type", "in": types}


def but(*types):
    return only(*[t for t in ALL if t not in types])


def defaults(*rules):
    """x-solidcraft-defaults: (value, types...) per rule."""
    return [{"when": only(*types), "value": value} for value, *types in rules]


def num(title, visible, default=None, **bounds):
    p = {"type": "number", "title": title, **bounds}
    if default is not None:
        p["default"] = default
    p["x-solidcraft-visible-when"] = visible
    return p


def integer(title, visible, default=None, **bounds):
    p = num(title, visible, default, **bounds)
    p["type"] = "integer"
    return p


def choice(title, visible, default, options):
    return {"type": "string", "title": title, "default": default,
            "oneOf": [{"const": c, "title": t} for c, t in options],
            "x-solidcraft-visible-when": visible}


HAND = [("right", "Right hand"), ("left", "Left hand")]

props = {
    # Each option shows its picture in the dropdown (build.sh ships icons/<type>.svg there).
    "type": {"type": "string", "title": "Type", "default": "spur",
             "oneOf": [{"const": t, "title": title, "x-solidcraft-icon": f"icons/types/{t}.svg"} for t, title in TYPES]},

    # Size
    "teeth": integer("Teeth", only("spur", "helical", "herringbone", "internal", "rack", "bevel", "worm-wheel", "cycloidal"),
                     20, minimum=1, maximum=500),
    "module": num("Module (mm)", but("cycloidal-drive"), 2, minimum=0.1, maximum=50),
    "pressure_angle": num("Pressure angle (°)", but("cycloidal", "cycloidal-drive"), 20, minimum=10, maximum=35),
    "thickness": num("Face width (mm)", but("bevel", "hypoid", "worm"), 10, exclusiveMinimum=0),

    # Helical gears and worms
    "helix_angle": num("Helix angle (°)", only("helical", "herringbone"), 20, exclusiveMinimum=0, maximum=45),
    "hand": choice("Hand", only("helical", "herringbone", "worm", "worm-wheel", "hypoid"), "right", HAND),
    "starts": integer("Thread starts", only("worm", "worm-wheel"), 1, minimum=1, maximum=6),
    "diameter_factor": num("Diameter factor q", only("worm", "worm-wheel"), 10, minimum=5, maximum=30),
    "length": num("Worm length (mm)", only("worm"), exclusiveMinimum=0),

    # Pairs and sets
    "mate_teeth": integer("Mating gear's teeth", only("bevel", "cycloidal"), 20, minimum=6, maximum=300),
    "pinion_teeth": integer("Pinion teeth", only("rack", "internal", "hypoid"), 16, minimum=0, maximum=300),
    "gear_teeth": integer("Ring gear teeth", only("hypoid"), 37, minimum=6, maximum=150),
    "member": choice("Build", only("hypoid"), "pair", [("pair", "Ring gear and pinion, in mesh"), ("gear", "Ring gear only"), ("pinion", "Pinion only")]),
    "build": choice("Build", only("bevel", "cycloidal"), "both", [("both", "Gear and mate, in mesh"), ("gear", "This gear only")]),
    "sun_teeth": integer("Sun teeth", only("planetary"), 12, minimum=6, maximum=150),
    "planet_teeth": integer("Planet teeth", only("planetary"), 18, minimum=6, maximum=150),
    "planets": integer("Planets", only("planetary"), 3, minimum=2, maximum=12),

    # Cones
    "face_width": num("Face width (mm, 0 = auto)", only("bevel", "hypoid"), 0, minimum=0),
    "spiral_angle": num("Ring gear spiral angle (°)", only("hypoid"), 30, minimum=0, maximum=45),
    "offset": num("Offset between the axes (mm)", only("hypoid"), 8, minimum=0),

    # Bodies around the teeth
    "rim": num("Rim (mm)", only("internal", "planetary"), exclusiveMinimum=0),
    "back": num("Bar depth below the teeth (mm)", only("rack"), exclusiveMinimum=0),
    "bore": num("Bore (mm, 0 = none)", only("spur", "helical", "herringbone", "bevel", "hypoid", "worm", "worm-wheel", "cycloidal"), 0, minimum=0),
    "pinion_bore": num("Pinion bore (mm, 0 = none)", only("rack", "hypoid"), 0, minimum=0),
    "mate_bore": num("Mate bore (mm, 0 = none)", only("bevel", "cycloidal"), 0, minimum=0),
    "sun_bore": num("Sun bore (mm, 0 = none)", only("planetary"), 0, minimum=0),
    "planet_bore": num("Planet bore (mm, 0 = none)", only("planetary"), 0, minimum=0),

    # Tooth modifications
    "profile_shift": num("Profile shift x", only(*MODDED), 0, minimum=-0.6, maximum=1.2),
    "root_fillet": num("Root fillet (× module)", only(*MODDED, "planetary"), 0, minimum=0, maximum=0.6),
    "tip_relief": num("Tip relief (mm)", only(*MODDED, "planetary"), 0, minimum=0),
    "crowning": num("Crowning (mm)", only("spur"), 0, minimum=0),
    "backlash": num("Backlash (mm)", but("cycloidal-drive"), 0, minimum=0),

    # Cycloidal drive
    "pins": integer("Pins (ratio = pins − 1)", only("cycloidal-drive"), 12, minimum=4, maximum=60),
    "pin_circle_diameter": num("Pin circle diameter (mm)", only("cycloidal-drive"), 60, minimum=10),
    "pin_diameter": num("Pin diameter (mm)", only("cycloidal-drive"), 6, exclusiveMinimum=0),
    "eccentricity": num("Eccentricity (mm)", only("cycloidal-drive"), 1.5, exclusiveMinimum=0),
    "housing_wall": num("Housing wall (mm)", only("cycloidal-drive"), 5, exclusiveMinimum=0),
    "disc_bore": num("Disc bore (mm, 0 = none)", only("cycloidal-drive"), 0, minimum=0),
    "output_holes": integer("Output holes (0 = none)", only("cycloidal-drive"), 0, minimum=0, maximum=24),
    "output_pin_diameter": num("Output pin diameter (mm)", only("cycloidal-drive"), 5, exclusiveMinimum=0),
    "output_circle_diameter": num("Output hole circle (mm)", only("cycloidal-drive"), exclusiveMinimum=0),
    "lobe_points": integer("Points per lobe", only("cycloidal-drive"), 60, minimum=8, maximum=200),

    # Drawing
    "pitch_geometry": {"type": "boolean", "title": "Pitch circle", "default": False,
                       "x-solidcraft-visible-when": but("worm", "cycloidal-drive")},
    "plane": {"type": "string", "title": "Plane", "enum": ["XY", "XZ", "YZ"], "default": "XY"},
    "flank_points": integer("Points per flank", but("cycloidal-drive", "hypoid"), 8, minimum=2, maximum=40),
}

# Defaults that differ by type (the plugin's own defaults when a field is left out). Every type
# that shows the field gets a rule: SolidCraft keeps the previous type's conditional value when no
# rule matches, so a field would otherwise carry, say, herringbone's face width into a planetary set.
def by_type(key, special, base):
    shown = [t for t in ALL if holds(props[key]["x-solidcraft-visible-when"], t)]
    rules = [(value, *[t for t in types if t in shown]) for value, *types in special]
    rest = [t for t in shown if not any(t in r[1:] for r in special)]
    if rest:
        rules.append((base, *rest))
    props[key]["x-solidcraft-defaults"] = defaults(*[r for r in rules if len(r) > 1])


def holds(cond, t):
    return cond.get("eq") == t or t in cond.get("in", [])


by_type("teeth", [(60, "internal", "cycloidal"), (30, "worm-wheel")], 20)
by_type("module", [(1, "cycloidal")], 2)
by_type("thickness", [(20, "herringbone"), (6, "cycloidal"), (8, "cycloidal-drive")], 10)
by_type("hand", [("left", "hypoid")], "right")
by_type("mate_teeth", [(10, "cycloidal")], 20)
by_type("pinion_teeth", [(0, "internal"), (11, "hypoid")], 16)
by_type("flank_points", [(12, "cycloidal")], 8)
props["hand"]["description"] = "For a hypoid pair: the pinion's hand (the ring gear takes the other)."
props["pinion_teeth"]["description"] = "Rack: the pinion built with it (0 = rack only). Internal: a pinion to check the fit (0 = skip). Hypoid: the pinion."
props["pitch_geometry"]["description"] = "Adds each gear's pitch circle (a rack's pitch line) as construction geometry."

manifest = {
    "id": "gears",
    "name": "Gears",
    "version": VERSION,
    "description": "Spur, helical, herringbone, internal, planetary, rack, bevel, hypoid, worm and cycloidal gears from one Gear command.",
    "capabilities": ["commands@0.1"],
    "runtime": {
        "module": "gears.wasm",
        "commands": sorted([
            "component.activate", "component.create", "document.inspect", "occurrence.move",
            "sketch.circle.center", "sketch.create", "sketch.finish", "sketch.line",
            "solid.extrude", "solid.loft", "solid.pattern.circular", "solid.revolve", "solid.sweep",
        ]),
        "limits": {"fuel": 60000000000, "memory_mib": 64, "deadline_ms": 30000},
        "entries": [{
            "name": "gear",
            "slots": [{"kind": "menu", "name": "Gear"}, {"kind": "ribbon", "name": "Gear"}],
            "input_schema": {
                "type": "object",
                # The command's icon: ribbon button, menu rows and dialog header (SolidCraft 0.46+).
                # build.sh ships icons/gear-command.svg at this path.
                "x-solidcraft-icon": "icons/gear.svg",
                "x-solidcraft-field-order": "declared",
                "required": ["type"],
                "properties": props,
            },
        }],
    },
}

root = pathlib.Path(__file__).resolve().parent.parent
text = json.dumps(manifest, indent=1, ensure_ascii=False) + "\n"
(root / "package" / "plugin.json").write_text(text, encoding="utf-8")
print(f"package/plugin.json: {len(text.encode())} bytes (cap 65536 from SolidCraft 0.45)")
