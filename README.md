![Gear design, a SolidCraft plugin: 3D models of the spur, helical, herringbone, bevel, hypoid, worm and worm wheel, rack and pinion, planetary, cycloidal and cycloidal-drive gears it builds](icons/banner.png)

# Gears: a SolidCraft plugin

Twelve kinds of gear for [SolidCraft](https://github.com/tangency-labs/solidcraft), behind one
**Gear** button.

![The twelve gear types: spur, helical, herringbone, internal, planetary set, rack and pinion, bevel, hypoid, worm, worm wheel, cycloidal gear and cycloidal drive](icons/overview.png)

Click **Gear** (in the Plugins group on the Model tab, or the Plugins menu), pick a **Type**, and
the dialog shows only that type's options. The plugin computes the tooth profile and builds it
with ordinary SolidCraft commands, so the result is a normal sketch with an extrude or sweep that
you can edit later. Each gear is its own component, the whole run is one undo step, and the
plugin needs no file, network or settings access.

| Type | `type` value | Builds it as |
|---|---|---|
| Spur gear | `spur` | The profile (a closed sketch polyline, plus an optional bore circle), extruded |
| Helical gear | `helical` | The profile, swept along a straight line on the gear's axis with a twist |
| Herringbone gear | `herringbone` | Two helical halves swept outwards from mid-width with opposite twists, joined |
| Internal gear | `internal` | A ring with teeth on the inside: an outer circle and the toothed inner outline, extruded |
| Planetary set | `planetary` | A sun, its planets and a ring, each in its own component, all placed in mesh |
| Rack and pinion | `rack` | A straight rack, extruded, plus (optionally) a spur pinion extruded in mesh with it |
| Bevel gear | `bevel` | The heel profile, swept towards the cone apex while it shrinks; the bore is cut after |
| Hypoid gear | `hypoid` | A ring gear with face-milled (Formate) tooth spaces and the pinion generated from it, placed in mesh |
| Worm | `worm` | The worm's section square to its axis, swept with one turn per lead; long worms in joined sections |
| Worm wheel | `worm-wheel` | A helical gear that meshes with a `worm` |
| Cycloidal gear | `cycloidal` | A gear with cycloidal (clock-style) teeth, and optionally its mate, extruded in mesh |
| Cycloidal drive | `cycloidal-drive` | A cycloidal reducer's lobed disc and its pin housing, each in its own component |

## Install

**Requires SolidCraft 0.46.0 or later** (checked against SolidCraft's loaders and checks up to 0.55.0). The
Gear dialog shows and hides fields by type, which SolidCraft's dialogs support from 0.46.0; older
versions cannot draw it. On SolidCraft 0.43.0–0.45.x, use
[Gears 0.11.1](https://github.com/bbonsen/solidcraftGearsPlugin/tree/0.11.1-last-for-0.43),
which has one command per type. (SolidCraft 0.42.0 crashes on Run with any version.)

Download `gears-0.15.1.zip` from the
[latest release](https://github.com/bbonsen/solidcraftGearsPlugin/releases/latest). In SolidCraft
(desktop), open **Preferences > Plugins > Install plugin…** and pick it. (Take the zip named
`gears-…zip`, not GitHub's "Source code" archives.) It asks for no permissions. You can also install it from a script:

```json
[{"command":"plugin.install","params":{"path":"gears-0.15.1.zip"}}]
```

To upgrade an earlier version by script, add `"replace": true`. In Preferences, remove the old version first if installing over it is refused.

## The Gear command

One command, **Gear** (menu and dialog title "Gear", ribbon label "Gear"). Its first field,
**Type**, is a dropdown of the twelve types in the table above, each with its picture.

Each field carries `x-solidcraft-visible-when`, so the dialog shows only the fields the chosen type
uses, and leaves the rest out of Run and of the live preview. Fields whose default depends on the
type (teeth, face width, module, hand, mate and pinion teeth, points per flank) carry
`x-solidcraft-defaults`; each default matches what the plugin uses when the field is left out. The
sections below list each type's fields.

From a script, run the `gear` entry with a `type` (default `spur`):

```json
[{"command":"plugin.run","params":{"path":"plugins/gears","approval":"…","entry":"gear",
  "params":{"type":"helical","teeth":24,"helix_angle":25}}}]
```

`tools/make_manifest.py` writes `package/plugin.json`: edit the field list there.

**The Gear command's icon** (ribbon button, menu rows and dialog header) is
`icons/gear-command.svg`, shipped in the package as `icons/gear.svg` and named by
`x-solidcraft-icon` at the top of the entry's `input_schema`:

![The Gear icon at 96, 48, 32, 24 and 16 px in the light and dark themes](icons/gear-command-preview.png)

It is drawn as SolidCraft's own modelling icons are: an isometric gear with the style guide's
projection, made from the plugin's own 8-tooth spur profile (`tools/make_plugin_icon.py`), with ink
outlines 2.55 wide and only icon palette roles (top face `active-1`, sides `active-2`, outlines
`ink`), so it follows the light and dark themes, the accent colour and the colour-vision settings.
It passes SolidCraft's plugin icon check (`solidcraft_icon_svg::parse`, as `plugin.check` runs it)
and the built-in icons' `lint_icons.py`.

**The Type dropdown shows a picture of each type**: `icons/<type>.svg`, shipped as
`icons/types/<type>.svg` and named by `x-solidcraft-icon` on each `oneOf` option. They are flat,
single-colour (`currentColor`) drawings from the same geometry the types build (the overview at
the top shows them), and every one passes SolidCraft's icon check, which matters because the
dropdown shows pictures only when every option has one. `icons/contact-sheet.png` shows them at
the 24 px dropdown size in the light and dark themes, and `tools/make_overview.py` redraws the
overview.

**The banner** at the top (`icons/banner.png`, the picture SolidCraft's plugin list shows) is a
render of real models: `engine-check`'s `banner_meshes` builds each type with the packaged plugin
in SolidCraft's engine and writes each body as an STL, and `tools/make_banner.py` lays them out
and renders them with three.js in headless Chromium:

```bash
(cd engine-check && cargo run --release --bin banner_meshes -- /tmp/gear-meshes)
python3 tools/make_banner.py /tmp/gear-meshes
```

They are drawn from the plugin's own geometry code (`cargo run --example icons` rewrites them):
the real tooth outlines for spur, internal, planetary, rack and pinion, worm wheel and both
cycloidal entries, and side views from the same formulas for helical, herringbone, bevel,
hypoid and worm (tooth lines turning at the helix angle, running to the cone apex, following the
thread). Teeth are few so they stay legible at toolbar size, and mating parts are drawn slightly
apart. They follow SolidCraft's icon conventions where a plugin can: `viewBox="0 0 64 64"` with
no fixed size, artwork centred inside 5…59, 2.55-unit lines with round caps and joins, and only
`currentColor`, so SolidCraft can tint them for its light and dark themes.

## Inputs (type `spur`)

| Field | Default | Meaning |
|---|---|---|
| `teeth` | 20 | 6–150 |
| `module` | 2 | Tooth size in mm. Pitch diameter = module × teeth |
| `pressure_angle` | 20 | 14.5, 20 or 25 degrees |
| `thickness` | 10 | Face width (extrude distance) in mm |
| `bore` | 0 | Centre hole diameter in mm. 0 means no hole |
| `backlash` | 0 | Thins each tooth by this much at the pitch circle, in mm |
| `plane` | XY | XY, XZ or YZ |
| `flank_points` | 8 | Points per tooth flank (2–40). More points give a smoother tooth but a heavier sketch |

The plugin returns the pitch, tip, root and base diameters. Two gears with the same module
and pressure angle mesh when their centres are **(z1 + z2) × module / 2** apart.

## Components and pitch geometry

**Every gear is a component of its own**, so it can be moved, turned and hidden on its own and
joined to other parts. Each run:

1. creates a component named like the gear (`Spur gear z20 m2`, `Planet 2 z12/18/48 m2`) inside
   the component that is active, **not grounded**, so it can be dragged and turned;
2. builds the gear in it, centred on the component's origin with tooth 0 on +x;
3. makes the component that was active before active again;
4. moves the gear's placement into mesh when it does not sit on the origin: the rack's pinion,
   the planets, the cycloidal mate and the cycloidal drive's disc.

**Names are always free.** Before building, each run reads the names already in the design
(`document.inspect`, read-only) and, when any of its names is taken, adds the first free suffix to
all of them: a second default spur gear is `Spur gear z20 m2 (2)`, with its sketches
`Spur gear z20 m2 (2) pitch circle` and so on. Names are compared ignoring case, as SolidCraft
compares sketch names. (SolidCraft 0.49 refuses a sketch named like another; 0.43 allowed it but
could then pick the wrong sketch by name.)

So a planet's component turns about the planet's own axis, and a pinion moved along its rack
keeps its teeth where they belong. Entries that build several gears make one component per gear:
rack and pinion 2, planetary 2 + planets, cycloidal pair 2, cycloidal drive 2 (disc and housing).

**Pitch geometry** is optional: tick **Pitch circle** (`"pitch_geometry": true`) and each gear's
component also gets a sketch of construction geometry, made after the body so it is never part of
a profile:

| Entry | Sketch | Where |
|---|---|---|
| spur, helical, herringbone, internal, planetary (every gear), worm wheel, cycloidal (both gears) | `<name> pitch circle`: the pitch circle (transverse, for helical gears) | On the top face (sketch plane + face width) |
| rack | `<name> pitch line`: y = 0 along the whole rack | On the top face |
| rack's pinion | `<name> pitch circle`: its reference pitch circle (with a profile shift, x × module off the pitch line) | On the top face |
| bevel, hypoid | `<name> pitch circle`: the pitch circle at the heel, where the module is given | On the heel plane |

The worm and the cycloidal drive draw none.

## Tooth modifications

![Profile shift, root fillet and tip relief against the standard tooth (dashed)](preview-mods.png)

| Field | Default | Meaning | Entries |
|---|---|---|---|
| `profile_shift` | 0 | Profile shift coefficient x, −0.6 to 1.2 | `spur`, `helical`, `herringbone`, `rack` (pinion) |
| `root_fillet` | 0 | Root fillet radius as a multiple of the module, 0–0.6; 0.38 is the standard rack's | those, and `planetary` (sun and planets) |
| `tip_relief` | 0 | Material removed from each flank at the tip, mm, up to 0.2 × module | same as `root_fillet` |
| `relief_length` | 0.5 | Where the relief starts, as a fraction of the addendum down from the tip. Not on the forms; scripts can set it | same as `root_fillet` |
| `crowning` | 0 | Material removed from each flank at both faces, mm, up to 0.1 × module | `spur` |

- **Profile shift** moves the tooth outward by x × module. Tip and root move out by that much,
  and the tooth thickens at the pitch circle by 2·x·module·tan α. A positive shift strengthens
  a small pinion's root and avoids undercut: when a gear has too few teeth, the reply's warning
  gives the shift that cures it (about 0.41 for 10 teeth at 20°). On helical gears the shift is
  in the normal plane. A mate shifted the opposite way (x2 = −x1) keeps the standard centre
  distance. Otherwise the gears sit further apart, at the operating distance from
  inv αw = inv α + 2·tan α·(x1 + x2)/(z1 + z2); the reply gives the formula. The `rack` type
  moves a shifted pinion out by x × module so it stays in mesh. Planetary sets have no shift
  input, because placing the planets relies on standard centre distances.
- **Root fillet** replaces the sharp corner where the flank meets the root circle with an arc of
  that radius, tangent to both. It is refused if it does not fit the tooth space.
- **Tip relief** thins each flank linearly, from nothing at the start radius to `tip_relief` at
  the tip, so the teeth go in and out of mesh more smoothly under load.
- **Crowning** thins each tooth toward both faces along a parabola, to nothing at mid-width, so
  a slightly misaligned pair still bears in the middle. The tooth then varies along the face, so
  a crowned spur is a loft through 7 sections (`solid.loft`) instead of an extrude. Crowning is
  only available on straight-toothed spur gears.

Internal, bevel, hypoid, worm and cycloidal types do not take these modifications.

## Extra inputs (type `helical`)

`helical` takes every input above, plus:

| Field | Default | Meaning |
|---|---|---|
| `helix_angle` | 20 | Helix angle β, more than 0 and up to 45 degrees |
| `hand` | right | `right` or `left` |

For a helical gear, `module`, `pressure_angle` and `backlash` are **normal** values, as a
catalogue or hob gives them. The plugin draws the profile in the transverse plane:

- transverse module = module / cos β
- transverse pressure angle = atan(tan α / cos β)
- pitch diameter = teeth × module / cos β
- addendum and dedendum stay 1 and 1.25 normal modules

The sweep twists the profile by face width × tan β / pitch radius. A right-hand gear twists
right-handed about its axis as it advances along it. The plugin also returns the transverse
module and pressure angle, the twist and the lead.

Two helical gears on parallel shafts mesh when they have the same normal module, pressure angle
and helix angle, and **opposite hands**. Their centres sit (z1 + z2) × transverse module / 2
apart.

## Herringbone (type `herringbone`)

Takes the same inputs as `helical`, with a default face width of 20 mm. `hand` is the hand of
the half on the +normal side; the other half has the opposite hand. A mating herringbone gear
needs the same helix angle and the opposite hand. The halves cancel each other's thrust, so the
gear needs no thrust bearing.

## Straight bevel gears (type `bevel`, shafts at 90°)

| Field | Default | Meaning |
|---|---|---|
| `teeth` | 20 | This gear's teeth |
| `mate_teeth` | 20 | The mating gear's teeth (equal teeth make a 45° miter pair) |
| `module` | 2 | Module at the large end (heel) |
| `pressure_angle` | 20 | 14.5, 20 or 25 degrees |
| `face_width` | 0 | Tooth length along the cone in mm. 0 means a third of the cone distance; at most half |
| `build` | both | `both`: the gear and its mate, placed in mesh; `gear`: this gear only |
| `mate_bore` | 0 | The mate's bore, mm |

`bore`, `backlash`, `plane` and `flank_points` work as for `spur`.

**The pair.** By default both gears are built, each in its own component: this gear on the
sketch plane, axis along its normal, and its mate (`mate_teeth`, same module) with its axis at
90°, the two pitch cones touching along a common line and meeting at the cone apex, turned so a
tooth space faces this gear's tooth. Straight teeth mesh: a test samples both tooth surfaces
along the whole face and finds no point of either inside the other (and finds them clashing
deep when the mate is turned half a tooth).

**The teeth.** The pitch angle is atan(teeth / mate_teeth). Teeth are drawn with Tredgold's
approximation, the usual way straight bevel teeth are drawn: on the back cone, as a spur gear of
radius r / cos(pitch angle). Every surface of a straight bevel tooth is a cone through the apex,
so the plugin projects that outline from the apex onto a flat back face at the heel's root
circle, sweeps it towards the apex while it shrinks, and trims the result to the back cone at the
heel and the front cone at the toe (a revolve cut). The teeth are whole, 2.25 × module deep along
the back cone at any pitch angle, and the outside diameter is d + 2 × module × cos(pitch angle).
Gears up to 0.13.0 laid the outline flat into the plane, which thinned the teeth by
cos²(pitch angle): flat gears such as a hypoid ring gear came out "squished".

The reply gives each gear's pitch angle, cone distance and apex distance (from its back face).

## Worms (type `worm`) and worm wheels (type `worm-wheel`)

| Field | Default | Meaning |
|---|---|---|
| `module` | 2 | Axial module: the thread's axial pitch is π × module |
| `starts` | 1 | Thread starts, 1–6. Gear ratio = wheel teeth / starts |
| `diameter_factor` | 10 | q, 5–30: worm pitch diameter = q × module. A worm wheel needs q ≥ starts: its helix angle is the lead angle atan(starts / q), at most 45° |
| `pressure_angle` | 20 | Axial pressure angle |
| `hand` | right | `right` or `left` |
| `length` | 6 axial pitches | Worm length in mm (`worm` only; at most 40 turns of the thread) |
| `teeth` | 30 | Wheel teeth (`worm-wheel` only) |
| `thickness` | 10 | Wheel face width in mm (`worm-wheel` only) |

`bore`, `backlash`, `plane` and `flank_points` work as for `spur`.

The worm has a straight-sided axial profile (type ZA, Archimedean), with addendum 1 × module and
dedendum 1.25 × module. Cut square to its axis, such a worm is a gear outline with one tooth per
start. The plugin draws that section and sweeps it with a twist of one turn per lead, which is
the exact thread. A SolidCraft sweep twists at most four turns, so a longer worm is built from
sections of up to 3.5 turns. Each section starts where the last one ended, turned to match, and
joins the body.

The wheel is a helical gear with the same transverse module and pressure angle as the worm's
axial ones, and a helix angle equal to the worm's lead angle, with the same hand. Its axis
crosses the worm's at 90°, `centre_distance_mm` (returned) away. A real worm wheel is throated:
its rim curves to wrap around the worm. This one is not, so the teeth touch at points rather
than along lines. That is fine for light loads and 3D printing.

## Internal gears (type `internal`)

| Field | Default | Meaning |
|---|---|---|
| `teeth` | 60 | 12–300 |
| `module` | 2 | |
| `pressure_angle` | 20 | 14.5, 20 or 25 degrees |
| `thickness` | 10 | Face width, mm |
| `rim` | 3 × module | Solid rim outside the tooth roots, mm |
| `pinion_teeth` | 0 | Optional: the pinion you plan to run inside, to warn about tip interference |

`backlash`, `plane` and `flank_points` work as for `spur`.

The ring's teeth point inwards: their tips are at pitch − module and their roots at
pitch + 1.25 × module. A ring's tooth spaces have the shape of an external gear's teeth, so the
inner outline is built as one, and a tooth is centred on +x. Any spur gear with the same module
and pressure angle meshes inside, its centre (ring teeth − pinion teeth) × module / 2 from the
ring's centre. Keep the ring at least 12 teeth larger than the pinion (15 below 20°), or the tips
interfere. Below about 34 teeth at 20°, the ring's tips lie inside the base circle, so their
innermost part is radial rather than involute; the reply warns.

## Planetary gear sets (type `planetary`)

![A 12/18/48 set with three planets](preview-planetary.png)

| Field | Default | Meaning |
|---|---|---|
| `sun_teeth` | 12 | |
| `planet_teeth` | 18 | |
| `planets` | 3 | 2–12 planets, evenly spaced |
| `module` | 2 | Shared by all parts |
| `pressure_angle` | 20 | 14.5, 20 or 25 degrees |
| `thickness` | 10 | Face width of every part, mm |
| `rim` | 3 × module | The ring's rim outside its tooth roots, mm |
| `sun_bore`, `planet_bore` | 0 | Bore diameters, mm |

`backlash`, `plane` and `flank_points` work as for `spur`.

The ring has sun + 2 × planet teeth. Every gear is a component of its own (see
[Components](#components-and-pitch-geometry)): the sun and ring sit on the origin, the planets on
the carrier circle (the first on +x), each turned so it meshes with both the sun and the ring.

Planets can only be spaced evenly when (sun teeth + ring teeth) divides by the number of planets,
and neighbouring planets must not touch; the command refuses a set that breaks either rule and says
which. With the ring held, the sun drives the carrier at 1 + ring/sun teeth : 1 (5 : 1 for the
default set). The reply also gives the carrier radius and each planet's centre for building a
carrier.

## Cycloidal gears (types `cycloidal` and `cycloidal-drive`)

![Cycloidal teeth in mesh, and a cycloidal drive](preview-cycloidal.png)

### Cycloidal teeth (`cycloidal`)

| Field | Default | Meaning |
|---|---|---|
| `teeth` | 60 | This gear's teeth |
| `mate_teeth` | 10 | The mating gear's teeth: cycloidal teeth are drawn for one mate |
| `module` | 1 | Module of both gears |
| `build` | both | `both` builds the mate too, placed in mesh on +x; `gear` builds this gear alone |
| `thickness` | 6 | Face width, mm |
| `bore`, `mate_bore` | 0 | Bore diameters, mm |

`backlash`, `plane` and `flank_points` (default 12) work as for `spur`.

This is the classic clockmaking layout. Above the pitch circle, each flank is an epicycloid
traced by a circle half the size of the mate's pitch circle. Below it, the flank is a straight
radial line, which is the hypocycloid of a circle half this gear's own pitch size. The addendum is
one module, or less where a small pinion's flanks would meet first. Unlike involute gears,
cycloidal gears run correctly only with the mate they were drawn for and exactly at their centre
distance, (teeth + mate teeth) × module / 2; the reply gives it.

### Cycloidal drives (`cycloidal-drive`)

| Field | Default | Meaning |
|---|---|---|
| `pins` | 12 | Pins in the housing, 4–60. The disc has one lobe fewer; ratio = pins − 1 |
| `pin_circle_diameter` | 60 | Diameter of the circle through the pin centres, mm |
| `pin_diameter` | 6 | mm |
| `eccentricity` | 1.5 | Offset of the disc on the input eccentric, mm; less than pin circle radius / pins |
| `thickness` | 8 | Disc and housing thickness, mm |
| `housing_wall` | 5 | Housing wall outside the pin circle, mm |
| `disc_bore` | 0 | Bore for the eccentric's bearing, mm |
| `output_holes` | 0 | Holes for output pins, on a circle about the disc's centre |
| `output_pin_diameter` | 5 | The holes are this + 2 × eccentricity, so the pins can orbit inside them |
| `output_circle_diameter` | between bore and lobes | Circle the output holes sit on, mm |
| `lobe_points` | 60 | Points per lobe |
| `plane` | XY | |

It builds two bodies:

- **Disc:** the exact cycloid offset by the pin radius, from the standard parametric equation for
  the disc's outline. It's placed as it sits with the eccentric pointing along +x, so its centre
  is at (eccentricity, 0) and it touches every pin.
- **Housing:** a ring whose bore is the pin circle with each pin's inner half standing in from
  it. That makes the pins part of the housing, which suits 3D printing; for steel pins or
  rollers, drill the pin holes yourself.

One turn of the input eccentric moves the disc back by one lobe, so the output turns at
1 / (pins − 1) of the input speed, in the opposite direction. With the default 60 points per
lobe, the outline's straight segments sit within about 0.008 mm of the true curve.
The command refuses an eccentricity or pin size that would make the disc's outline fold over
itself, and output holes that do not fit.

## Rack and pinion (type `rack`)

| Field | Default | Meaning |
|---|---|---|
| `teeth` | 20 | Rack teeth, 1–500. Rack length = teeth × π × module |
| `module` | 2 | Module of the rack and pinion |
| `pressure_angle` | 20 | 14.5, 20 or 25 degrees |
| `thickness` | 10 | Face width of both parts, mm |
| `back` | 2.5 × module | Depth of solid bar below the tooth roots, mm |
| `pinion_teeth` | 16 | Teeth of the matching spur pinion. 0 builds the rack alone |
| `pinion_bore` | 0 | Pinion bore diameter, mm |

`backlash`, `plane` and `flank_points` work as for `spur`. Backlash thins the teeth of both parts.

The rack's teeth have straight flanks at the pressure angle, so its outline is exact. In the
sketch plane, the rack runs along +x from x = 0 and its pitch line is y = 0. The tips are at
y = module and the roots at y = −1.25 × module. The pinion is placed over the middle rack tooth,
with its pitch circle touching the pitch line, and turned so one of its tooth gaps straddles that
tooth. The rack and the pinion are components of their own. One pinion turn moves the rack
π × module × pinion teeth.
Any spur gear of type `spur` with the same module and pressure angle meshes with the rack.

## Hypoid gears (type `hypoid`)

A hypoid pair is a spiral bevel pair whose pinion axis is offset from the gear's, so the shafts
cross without meeting. By default the command builds the pair: the ring gear and the pinion, each
in its own component, placed in mesh. The pinion is generated from the ring gear, so the two
mesh: they do not overlap in any position, and they touch with the backlash you set.

| Field | Default | Meaning |
|---|---|---|
| `member` | pair | `pair` (ring gear and pinion, in mesh), `gear` (the ring gear only) or `pinion` (the pinion only) |
| `gear_teeth` | 37 | Ring gear teeth |
| `pinion_teeth` | 11 | Pinion teeth (not more than the gear's) |
| `module` | 2 | The gear's module at the heel |
| `pressure_angle` | 20 | Normal pressure angle: the cutter's blade angle |
| `spiral_angle` | 30 | The ring gear's spiral angle at mid-face, 0–45 degrees. 0 gives curved teeth with no spiral angle in the middle (Zerol) |
| `offset` | 8 | Distance between the axes, mm, up to a quarter of the gear's pitch diameter. 0 gives a spiral bevel pair |
| `hand` | left | The pinion's hand; the gear takes the other |
| `face_width` | 0 | Tooth length along the cone, mm. 0 means 0.3 × the gear's cone distance |
| `pinion_bore` | 0 | The pinion's bore in a pair, mm (`bore` is the ring gear's, or the single member's) |

`bore`, `backlash` and `plane` work as for `spur` (`flank_points` is not used: the blades are
straight and the pinion is sampled at a fixed fineness). `backlash` (normal) is taken off each
member: the ring gear's tooth spaces are that much wider, the pinion's teeth that much
thinner.

**Sizing** follows the usual first-order rules:

- offset angle ε: sin ε = offset / gear pitch radius
- pinion spiral angle = gear spiral angle + ε (the offset goes to the side that makes it larger,
  as in real hypoid pairs: a larger, stronger pinion)
- both members share the normal module, so the pinion's heel module is
  module × cos(gear spiral) / cos(pinion spiral)
- pitch cone angles as for a bevel pair with the same tooth counts

**The ring gear** is cut the way Gleason's Formate ring gears are: each tooth space is the path
of a face-mill cutter, a ring of straight-sided blades (at the pressure angle) turning about an
axis square to the root cone. The plugin turns the blank (back cone, face cone, front cone),
revolves the blades' section about the cutter's axis to cut one tooth space, and patterns that
cut round the gear. The slot is half the mean normal pitch wide at the pitch cone, and the
cutter's radius is 0.9 × the cone distance, so the spiral angle grows from toe to heel.

**The pinion** is generated from that ring gear, as a hypoid generator cuts one: the ring gear is
rolled through the pinion blank in mesh (the pinion turning gear teeth / pinion teeth times as
fast), and wherever it passes, material goes. For the root and tip clearance the rolling gear is a
quarter module taller and its tooth spaces a quarter module shallower. The plugin works this out
in 15 sections square to the pinion's axis, 48 directions per tooth each, and lofts them; the
pinion is then trimmed to its back and front cones. In a pair, it is placed exactly where it
was generated.

What was checked: the generated pinion turned through a whole revolution against the ring gear
as built (331 positions the generator never sampled, the loft's in-between points included) has
no point inside it, for spiral angles 0–35° and offsets 0–12 mm, either hand; turned on its own,
it meets the ring gear after 0.12–0.17 mm of play with 0.1 mm backlash; and its teeth reach their
tip cone. Then in SolidCraft 0.55.0's own engine (`engine-check/`: the plugin run in its runtime on
a real session, the pair turned through the mesh, SolidCraft's exact `inspect.clearance` between
the bodies), for the default pair, a right-hand pinion at 35° and 12 mm, and spiral 0 with no
offset: 0 mm³ of overlap at every position, and an overlap as soon as the pinion is turned
0.3–0.4 mm against the ring gear.

Generating takes about a second; a pair is about 75 commands, and SolidCraft took 35–55 s to
build one in that check (the loft, the tooth-space pattern and the cone trims take the time). If the plugin stops with "the ring
gear cuts into the pinion's body", the pinion is too small for the gear at that offset and
spiral angle: use a smaller offset or spiral angle, or more pinion teeth.

## Geometry

![A 20-tooth spur gear meshing with a 12-tooth pinion, a bevel gear's heel profile, and worm sections](preview.png)

Spur, helical and herringbone gears have standard full-depth teeth:

- addendum = 1 × module
- dedendum = 1.25 × module
- no profile shift

Each flank is an involute of the base circle, approximated by a polyline. When the root
circle lies inside the base circle, the flank continues to the root as a straight radial
line. Root and tip lands are short polyline arcs. Undercut is not modelled: below about 17
teeth at 20° (fewer for a helical gear), the plugin returns a warning, and a real cut gear
would differ near the root.

## Build

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-tools
./build.sh          # tests, builds the component, writes gears-0.15.1.zip
```

To release: bump `VERSION` in `tools/make_manifest.py`, run `./build.sh`, add
`release-notes/<version>.md`, and commit all of it (the zip included) to `main`. The Release
workflow (`.github/workflows/release.yml`) then tags `v<version>` and publishes the release with
those notes and the zip, after checking that the zip's manifest carries that version. It does
nothing when that version is already released, and can be run by hand from the Actions tab.

`host-check/` runs the packaged component inside SolidCraft's real runtime crate
(`craft-plugin-wasm`), using a host that records each command call. It expects a SolidCraft
checkout next to this repository:

```bash
git clone --depth 1 --branch v0.49.1 https://github.com/tangency-labs/solidcraft ../solidcraft
cd host-check && cargo run --release
```

`engine-check/` uses the same checkout, with SolidCraft's whole engine. As it stands it is for
SolidCraft 0.6x, which needs its command families registered at start-up. SolidCraft 0.55.0, the
version the hypoid check above was recorded with, has no function for that, so leave it out there:

```bash
cd engine-check
cargo run --release --bin engine-check                        # SolidCraft 0.6x checkout
cargo run --release --bin engine-check --no-default-features  # SolidCraft v0.55.0 checkout
```

`banner_meshes` takes the same switch.

`wit/plugin.wit` is copied unchanged from SolidCraft (`crates/craft-plugin/wit/plugin.wit`,
MIT OR Apache-2.0).

## How SolidCraft plugins work (craft:plugin@0.1.0, experimental)

- A plugin is a WebAssembly **component** (not a plain core module) plus `plugin.json`.
- It runs sandboxed: no WASI, no network, and fuel, memory and deadline limits.
- It can only call the SolidCraft commands listed in the manifest's `runtime.commands`.
  These are the same commands MCP clients use. It gets JSON results back.
- `runtime.entries` declares each entry's input schema (this plugin has one, `gear`). SolidCraft
  draws the form from that schema and calls the component's `execute(entry, params)` export.
- A successful call is committed as one undo step. Any error rolls back the whole call.
- Plugins can't keep data between runs yet. The `storage` capability will add that.
  There are no custom panels and no parametric re-run: changing the gear means running
  the plugin again.

## Status

`spur` 0.10.0 has been run in SolidCraft 0.43.0. Every type has been run in SolidCraft's plugin
runtime with a host that records each command call, but the others have not yet been tried in
the SolidCraft app itself. That includes the components, their placement with `occurrence.move`
and the pitch sketches added in 0.11.0. The plugin is built for `craft:plugin@0.1.0`, which
SolidCraft 0.43.0 runs and 0.49.1 still serves unchanged. 0.12.0's single Gear dialog has been
checked with SolidCraft 0.46.0's and 0.49.1's own manifest loaders and 0.49.1's input preparation
(each type receives exactly its own fields), but not yet drawn in the app. A crowned spur's loft through 7 sections of
hundreds of segments each is also untested in the app. Sweeping a profile with hundreds of segments,
with a twist or a scale, is the heaviest step. If it is slow or fails, lower `flank_points`.
The joins between worm sections and between herringbone halves meet face to face, which is the
case most likely to trouble a CAD kernel; if one fails, send the error.

## License

[MIT](LICENSE). `wit/plugin.wit` is SolidCraft's plugin interface, copied unchanged and
licensed by its authors under MIT OR Apache-2.0.
