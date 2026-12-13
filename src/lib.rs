//! SolidCraft gear plugin: spur, helical, herringbone, straight bevel and worm gears, plus a
//! wheel to mate with a worm. Each entry computes a tooth profile and builds it with native
//! sketches, extrudes and sweeps, so the result is an ordinary editable feature.

pub mod gear;
pub mod generate;

use generate::{generate_pinion, offset_side, Cutter, Fineness, Formate, Generated};
use gear::{bevel_pair_frame, BevelGear, CycloidalDrive, CycloidalGear, Frame, Hypoid, InternalGear, Mods, Placement, Planetary, Rack, SpurGear, Worm};
use serde_json::{json, Value};
use std::f64::consts::PI;

/// A failure reported back to the host, mirroring the WIT `plugin-error` cases we use.
#[derive(Debug)]
pub enum Failure {
    Input(&'static str, String),
    Command(String, String),
    Cancelled,
}

/// The host calls the plugin needs. Lets `build` run in native tests with a fake host.
pub trait Host {
    fn run(&mut self, command: &str, args: Value) -> Result<Value, Failure>;
    fn progress(&mut self, fraction: f32, message: &str);
    fn cancelled(&mut self) -> bool;
}

fn num(params: &Value, key: &'static str, default: f64) -> Result<f64, Failure> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| Failure::Input(key, "must be a number".into())),
    }
}

fn int(params: &Value, key: &'static str, default: u32) -> Result<u32, Failure> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .ok_or_else(|| Failure::Input(key, "must be a whole number".into())),
    }
}

/// The plugin's entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Spur,
    Helical,
    Herringbone,
    Bevel,
    Worm,
    WormWheel,
    Rack,
    Hypoid,
    Internal,
    Planetary,
    Cycloidal,
    CycloidalDrive,
}

impl Kind {
    pub fn from_entry(entry: &str) -> Option<Kind> {
        match entry {
            "spur" => Some(Kind::Spur),
            "helical" => Some(Kind::Helical),
            "herringbone" => Some(Kind::Herringbone),
            "bevel" => Some(Kind::Bevel),
            "worm" => Some(Kind::Worm),
            "worm-wheel" => Some(Kind::WormWheel),
            "rack" => Some(Kind::Rack),
            "hypoid" => Some(Kind::Hypoid),
            "internal" => Some(Kind::Internal),
            "planetary" => Some(Kind::Planetary),
            "cycloidal" => Some(Kind::Cycloidal),
            "cycloidal-drive" => Some(Kind::CycloidalDrive),
            _ => None,
        }
    }
}

/// Where the point `d` mm along `plane`'s normal from the origin lies in the path sketch, and
/// which plane that sketch is on. Sketch axes: XY → (+X, +Y), XZ → (+X, -Z), YZ → (+Y, +Z).
fn path_plane(plane: &str) -> &'static str {
    match plane {
        "XY" => "XZ",
        _ => "XY",
    }
}

/// A point of the gear's meridian (`radius` from its axis, `height` along it) in a sketch on
/// `path_plane(plane)`, which contains the axis: XY gears use XZ (x = X, y = −Z), XZ gears XY
/// (axis along y), YZ gears XY (axis along x).
fn meridian_point(plane: &str, radius: f64, height: f64) -> Value {
    let (r, h) = (round(radius), round(height));
    match plane {
        "XZ" => json!([r, h]),
        "YZ" => json!([h, r]),
        _ => json!([r, -h]),
    }
}

fn axis_point(plane: &str, d: f64) -> Value {
    let d = round(d);
    match plane {
        "XZ" => json!([0.0, d]), // normal +Y = XY sketch +y
        "YZ" => json!([d, 0.0]), // normal +X = XY sketch +x
        _ => json!([0.0, -d]),   // normal +Z = XZ sketch -y
    }
}

/// The inputs every entry shares.
struct Common {
    plane: &'static str,
    bore: f64,
    backlash: f64,
    flank_points: u32,
    /// Draw each gear's pitch circle (a rack's pitch line) as construction geometry.
    pitch: bool,
}

fn common(params: &Value) -> Result<Common, Failure> {
    let plane = match params.get("plane").and_then(Value::as_str).unwrap_or("XY") {
        "XY" => "XY",
        "XZ" => "XZ",
        "YZ" => "YZ",
        _ => return Err(Failure::Input("plane", "must be XY, XZ or YZ".into())),
    };
    Ok(Common {
        plane,
        bore: num(params, "bore", 0.0)?,
        backlash: num(params, "backlash", 0.0)?,
        flank_points: int(params, "flank_points", 8)?,
        pitch: match params.get("pitch_geometry") {
            None | Some(Value::Null) => false,
            Some(v) => v.as_bool().ok_or_else(|| Failure::Input("pitch_geometry", "must be true or false".into()))?,
        },
    })
}

fn length(params: &Value, key: &'static str, default: f64) -> Result<f64, Failure> {
    let v = num(params, key, default)?;
    if v > 0.0 && v <= 10_000.0 {
        Ok(v)
    } else {
        Err(Failure::Input(key, "must be more than 0 and at most 10000 mm".into()))
    }
}

/// True for right hand.
fn hand(params: &Value) -> Result<bool, Failure> {
    match params.get("hand").and_then(Value::as_str).unwrap_or("right") {
        "right" => Ok(true),
        "left" => Ok(false),
        _ => Err(Failure::Input("hand", "must be right or left".into())),
    }
}

fn check_bore(bore: f64, root_radius: f64) -> Result<(), Failure> {
    let max = 2.0 * root_radius * 0.9;
    if bore < 0.0 || bore >= max {
        return Err(Failure::Input("bore", format!("must be 0 (none) or less than {max:.3} mm")));
    }
    Ok(())
}

fn profile_err((f, r): (&'static str, String)) -> Failure {
    Failure::Input(f, r)
}

/// Sketch a closed profile (and optional bore at the origin) on `plane`, `offset` mm along its normal.
fn sketch_profile(host: &mut dyn Host, plane: &str, offset: f64, name: &str, pts: &[[f64; 2]], bore: f64) -> Result<(), Failure> {
    sketch_profile_at(host, plane, offset, name, pts, bore, [0.0, 0.0])
}

/// The sketch plane's x and y axes and normal in the coordinates of the component it is in.
/// Sketch axes: XY → (+X, +Y), XZ → (+X, −Z), YZ → (+Y, +Z); each normal is x × y.
fn plane_axes(plane: &str) -> [[f64; 3]; 3] {
    match plane {
        "XZ" => [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        "YZ" => [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        _ => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    }
}

/// The rigid move (row-major 3 × 4) that takes a part built about its component's origin on
/// `plane` to `place`: a turn about the plane's normal, then the move to the centre.
fn placement_matrix(plane: &str, place: Placement) -> Vec<f64> {
    let (sin, cos) = place.turn.sin_cos();
    frame_matrix(
        plane,
        &Frame {
            x: [cos, sin, 0.0],
            y: [-sin, cos, 0.0],
            z: [0.0, 0.0, 1.0],
            origin: [place.centre[0], place.centre[1], 0.0],
        },
    )
}

/// The rigid move (row-major 3 × 4) that takes a part built about its component's origin on
/// `plane` to `frame`, given in the plane's coordinates (x, y in it, z along its normal).
/// R = B·F·Bᵀ, with B the plane's axes and F the frame's; t = B·origin.
fn frame_matrix(plane: &str, frame: &Frame) -> Vec<f64> {
    let b = plane_axes(plane); // rows: the plane's x, y and normal in the component's coordinates
    let f = [frame.x, frame.y, frame.z]; // the frame's axes in plane coordinates
    let mut m = Vec::with_capacity(12);
    for i in 0..3 {
        for j in 0..3 {
            // Σₖₗ B[k][i] · f[l][k] · B[l][j]: column l of F is the frame's axis l.
            let mut v = 0.0;
            for k in 0..3 {
                for l in 0..3 {
                    v += b[k][i] * f[l][k] * b[l][j];
                }
            }
            // Full precision: SolidCraft checks |RᵀR − I| against 1e-9, and rounding to the
            // micrometre (as for sketch coordinates) leaves ~1e-7.
            m.push(v + 0.0);
        }
        m.push(round((0..3).map(|k| frame.origin[k] * b[k][i]).sum::<f64>()));
    }
    m
}

/// A gear being built in a component of its own.
struct Part {
    /// The component it was made in, active again once the part is done.
    parent: Value,
    /// Its placement there, for moving it into mesh.
    occurrence: Value,
}

/// The names already used in the design: features (sketches included) and bodies, lowercased.
/// Read once per run, before anything is built.
fn taken_names(host: &mut dyn Host) -> Result<Vec<String>, Failure> {
    let doc = host.run("document.inspect", json!({"measure": false, "timeline": "summary", "bodies": "names"}))?;
    let mut names = Vec::new();
    for key in ["timeline", "sketches", "bodies"] {
        for item in doc.get(key).and_then(Value::as_array).into_iter().flatten() {
            if let Some(n) = item.as_str().or_else(|| item.get("name").and_then(Value::as_str)) {
                names.push(n.trim().to_lowercase());
            }
        }
    }
    Ok(names)
}

/// The suffix that makes every one of `bases` free: "" when they are, else the first of " (2)",
/// " (3)" ... A name counts as used when anything is called it or `<name> …` (a part's own
/// sketches, such as `<name> axis` or `<name> pitch circle`). Compared ignoring case, as
/// SolidCraft compares sketch names.
fn free_suffix(taken: &[String], bases: &[&str]) -> String {
    let used = |name: &str| {
        let n = name.to_lowercase();
        let prefix = format!("{n} ");
        taken.iter().any(|t| *t == n || t.starts_with(&prefix))
    };
    let mut k = 1u32;
    loop {
        let suffix = if k == 1 { String::new() } else { format!(" ({k})") };
        if bases.iter().all(|b| !used(&format!("{b}{suffix}"))) || k >= 9999 {
            return suffix;
        }
        k += 1;
    }
}

/// `names` made unique in the design, all with the same suffix.
fn unique_names(host: &mut dyn Host, names: &[String]) -> Result<Vec<String>, Failure> {
    let taken = taken_names(host)?;
    let bases: Vec<&str> = names.iter().map(String::as_str).collect();
    let suffix = free_suffix(&taken, &bases);
    Ok(names.iter().map(|n| format!("{n}{suffix}")).collect())
}

/// Construction geometry for a part's pitch.
enum Pitch {
    None,
    /// A pitch circle of this radius about the part's origin.
    Circle(f64),
    /// A pitch line along x from 0 to this length (a rack).
    Line(f64),
}

/// Starts `name` as a component of its own inside the active one, not grounded so it can be
/// moved, and makes it active so everything built next lands in it.
fn begin_part(host: &mut dyn Host, name: &str) -> Result<Part, Failure> {
    let made = host.run("component.create", json!({"name": name, "grounded": false}))?;
    let parent = made.get("parent").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0));
    let occurrence = made.get("occurrence").cloned().unwrap_or(Value::Null);
    Ok(Part { parent, occurrence })
}

/// Finishes a part: its pitch sketch when asked for (made after the body, so it is never
/// part of a profile), the component it was made in active again, and the part moved into
/// `place` when that is not the origin.
fn end_part(host: &mut dyn Host, c: &Common, part: Part, name: &str, pitch: Pitch, offset: f64, place: Placement) -> Result<(), Failure> {
    let matrix = (place != Placement::ORIGIN).then(|| placement_matrix(c.plane, place));
    end_part_moved(host, c, part, name, pitch, offset, matrix)
}

/// `end_part` for a part placed anywhere in 3D: `matrix` is its rigid move (None: stays put).
fn end_part_moved(host: &mut dyn Host, c: &Common, part: Part, name: &str, pitch: Pitch, offset: f64, matrix: Option<Vec<f64>>) -> Result<(), Failure> {
    if c.pitch {
        match pitch {
            Pitch::None => {}
            Pitch::Circle(r) => {
                let mut args = json!({"plane": c.plane, "name": format!("{name} pitch circle")});
                if offset != 0.0 {
                    args["offset"] = json!(round(offset));
                }
                host.run("sketch.create", args)?;
                host.run("sketch.circle.center", json!({"center": [0.0, 0.0], "radius": round(r), "construction": true}))?;
                host.run("sketch.finish", json!({}))?;
            }
            Pitch::Line(len) => {
                let mut args = json!({"plane": c.plane, "name": format!("{name} pitch line")});
                if offset != 0.0 {
                    args["offset"] = json!(round(offset));
                }
                host.run("sketch.create", args)?;
                host.run("sketch.line", json!({"points": [[0.0, 0.0], [round(len), 0.0]], "construction": true}))?;
                host.run("sketch.finish", json!({}))?;
            }
        }
    }
    host.run("component.activate", json!({"component": part.parent}))?;
    if let Some(matrix) = matrix {
        if part.occurrence.is_null() {
            return Err(Failure::Command("component.create".into(), format!("no placement came back for {name}, so it cannot be moved into mesh")));
        }
        host.run("occurrence.move", json!({"occurrence": part.occurrence, "matrix": matrix}))?;
    }
    Ok(())
}

fn sketch_profile_at(
    host: &mut dyn Host,
    plane: &str,
    offset: f64,
    name: &str,
    pts: &[[f64; 2]],
    bore: f64,
    centre: [f64; 2],
) -> Result<(), Failure> {
    let mut args = json!({"plane": plane, "name": name});
    if offset != 0.0 {
        args["offset"] = json!(round(offset));
    }
    host.run("sketch.create", args)?;
    let pts: Vec<Value> = pts.iter().map(|p| json!([round(p[0]), round(p[1])])).collect();
    host.run("sketch.line", json!({"points": pts, "closed": true}))?;
    if bore > 0.0 {
        host.run("sketch.circle.center", json!({"center": [round(centre[0]), round(centre[1])], "diameter": bore}))?;
    }
    host.run("sketch.finish", json!({}))?;
    if host.cancelled() {
        return Err(Failure::Cancelled);
    }
    Ok(())
}

/// One sketch of straight path segments along the axis, each from `a` to `b` mm, named `id`.
fn sketch_axis(host: &mut dyn Host, plane: &str, name: &str, segments: &[(String, f64, f64)]) -> Result<(), Failure> {
    host.run("sketch.create", json!({"plane": path_plane(plane), "name": name}))?;
    for (id, a, b) in segments {
        host.run("sketch.line", json!({"points": [axis_point(plane, *a), axis_point(plane, *b)], "ids": [id]}))?;
    }
    host.run("sketch.finish", json!({}))?;
    Ok(())
}

/// Sweep `sketch` along `path` of `path_sketch`. The first sweep makes the body; later ones join it.
fn sweep(host: &mut dyn Host, sketch: &str, path_sketch: &str, path: &str, body: &str, first: bool, extra: Value) -> Result<(), Failure> {
    let mut args = json!({"sketch": sketch, "path_sketch": path_sketch, "path": [path], "body_name": body});
    if first {
        args["operation"] = json!("new");
    } else {
        args["operation"] = json!("join");
        args["targets"] = json!([body]);
    }
    if let (Some(a), Some(e)) = (args.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            a.insert(k.clone(), v.clone());
        }
    }
    host.run("solid.sweep", args)?;
    Ok(())
}

fn deg(x: f64) -> String {
    format!("{x:.6} deg")
}

/// Tooth modifications from the entry's inputs.
fn mods(params: &Value) -> Result<Mods, Failure> {
    Ok(Mods {
        shift: num(params, "profile_shift", 0.0)?,
        root_fillet: num(params, "root_fillet", 0.0)?,
        tip_relief: num(params, "tip_relief", 0.0)?,
        relief_length: num(params, "relief_length", 0.0)?,
    })
}

fn cylindrical_gear(params: &Value, c: &Common, helix_angle: f64) -> Result<SpurGear, Failure> {
    Ok(SpurGear {
        teeth: int(params, "teeth", 20)?,
        module: num(params, "module", 2.0)?,
        pressure_angle: num(params, "pressure_angle", 20.0)?,
        helix_angle,
        backlash: c.backlash,
        flank_points: c.flank_points,
        mods: mods(params)?,
    })
}

fn helix(params: &Value) -> Result<f64, Failure> {
    let beta = num(params, "helix_angle", 20.0)?;
    if beta.is_finite() && beta > 0.0 && beta <= 45.0 {
        Ok(beta)
    } else {
        Err(Failure::Input("helix_angle", "must be more than 0 and at most 45 degrees".into()))
    }
}

/// Facts about a spur, helical or herringbone gear (or worm wheel) for the reply.
fn describe(g: &SpurGear, name: &str) -> Value {
    let c = g.circles();
    let undercut = f64::from(g.teeth) < g.min_teeth_without_undercut();
    let mut out = json!({
        "body": name,
        "teeth": g.teeth,
        "module_mm": g.module,
        "pressure_angle_deg": g.pressure_angle,
        "pitch_diameter_mm": 2.0 * c.pitch,
        "tip_diameter_mm": 2.0 * c.tip,
        "root_diameter_mm": 2.0 * c.root,
        "base_diameter_mm": 2.0 * c.base,
        "centre_distance_note": "two meshing gears sit (z1 + z2) * transverse module / 2 apart",
        "warnings": if undercut {
            vec![format!(
                "{} teeth is below {:.1}: a real cut gear would be undercut; this profile is not. A profile shift of {:.3} avoids it",
                g.teeth,
                g.min_teeth_without_undercut(),
                g.shift_to_avoid_undercut()
            )]
        } else { vec![] },
    });
    if g.mods != Mods::default() {
        out["profile_shift"] = json!(g.mods.shift);
        out["root_fillet_mm"] = json!(g.mods.root_fillet * g.module);
        out["tip_relief_mm"] = json!(g.mods.tip_relief);
    }
    if g.mods.shift != 0.0 {
        out["centre_distance_note"] = json!(
            "with profile shift, a mate whose shift is the opposite (x2 = -x1) keeps the standard centre distance (z1 + z2) * transverse module / 2; otherwise the gears sit further apart: inv(aw) = inv(at) + 2 tan(an) (x1 + x2) / (z1 + z2), a = a0 cos(at) / cos(aw)"
        );
    }
    if g.helix_angle > 0.0 {
        out["helix_angle_deg"] = json!(g.helix_angle);
        out["transverse_module_mm"] = json!(g.transverse_module());
        out["transverse_pressure_angle_deg"] = json!(g.transverse_pressure_angle().to_degrees());
        out["lead_mm"] = json!(PI * 2.0 * c.pitch / g.helix_angle.to_radians().tan());
    }
    out
}

/// Sections in a crowned spur's loft (ends, mid-width and between).
const CROWN_SECTIONS: usize = 7;

/// Extra thinning of a crowned tooth (total, both flanks) at height `z` of face width `b`.
fn crown_thinning(c: f64, z: f64, b: f64) -> f64 {
    let t = 2.0 * z / b - 1.0;
    2.0 * c * t * t
}

/// Runs an entry. `gear` is the one the manifest declares: its `type` picks the kind (default
/// `spur`). The kinds' own names are also accepted as entries, for direct calls.
pub fn run_entry(host: &mut dyn Host, entry: &str, params: &Value) -> Result<Value, Failure> {
    let ty = if entry == "gear" {
        match params.get("type") {
            None | Some(Value::Null) => "spur",
            Some(v) => v.as_str().ok_or_else(|| Failure::Input("type", "must be a gear type name".into()))?,
        }
    } else {
        entry
    };
    let kind = Kind::from_entry(ty).ok_or_else(|| {
        if entry == "gear" {
            Failure::Input("type", format!("unknown gear type `{ty}`"))
        } else {
            Failure::Input("entry", format!("unknown entry {entry}"))
        }
    })?;
    let mut out = build(host, kind, params)?;
    out["type"] = json!(ty);
    Ok(out)
}

/// Build a gear. `params` is the entry's JSON input.
pub fn build(host: &mut dyn Host, kind: Kind, params: &Value) -> Result<Value, Failure> {
    let c = common(params)?;
    match kind {
        Kind::Spur | Kind::Helical | Kind::WormWheel => {
            let (g, right, mut extra) = if kind == Kind::WormWheel {
                let w = worm(params, &c)?;
                w.check_wheel().map_err(profile_err)?;
                let right = hand(params)?;
                let g = w.wheel(int(params, "teeth", 30)?);
                let wc = w.circles();
                let centre = wc.pitch + g.circles().pitch;
                let ratio = f64::from(g.teeth) / f64::from(w.starts);
                (g, right, json!({
                    "worm_pitch_diameter_mm": 2.0 * wc.pitch,
                    "centre_distance_mm": centre,
                    "ratio": ratio,
                    "mating_note": "the worm's axis crosses this wheel's axis at 90 degrees, centre_distance_mm away; use the same module, starts, diameter factor, pressure angle and hand",
                    "approximation": "a helical wheel, not throated: line contact becomes point contact, fine for light loads and printing",
                }))
            } else if kind == Kind::Helical {
                let beta = helix(params)?;
                (cylindrical_gear(params, &c, beta)?, hand(params)?, json!({
                    "mating_note": "a mating gear on a parallel shaft needs the same helix angle and the opposite hand",
                }))
            } else {
                (cylindrical_gear(params, &c, 0.0)?, true, json!({}))
            };
            let thickness = length(params, "thickness", 10.0)?;
            let crown0 = if kind == Kind::Spur { num(params, "crowning", 0.0)? } else { 0.0 };
            if !(crown0.is_finite() && crown0 >= 0.0 && crown0 <= 0.1 * g.module) {
                return Err(Failure::Input("crowning", format!("must be 0..={:.3} mm (0.1 × module)", 0.1 * g.module)));
            }
            let first = SpurGear { backlash: g.backlash + crown_thinning(crown0, 0.0, thickness), ..g.clone() };
            let pts = first.profile().map_err(profile_err)?;
            check_bore(c.bore, g.circles().root)?;
            let name = match kind {
                Kind::Spur => format!("Spur gear z{} m{}", g.teeth, g.module),
                Kind::Helical => format!("Helical gear z{} m{} {}{}", g.teeth, g.module, if right { "RH" } else { "LH" }, g.helix_angle),
                _ => format!("Worm wheel z{} m{} {}", g.teeth, round(g.transverse_module()), if right { "RH" } else { "LH" }),
            };
            let name = unique_names(host, &[name])?.remove(0);
            host.progress(0.1, "sketching profile");
            let part = begin_part(host, &name)?;
            sketch_profile(host, c.plane, 0.0, &name, &pts, c.bore)?;
            let mut out = describe(&g, &name);
            let crowning = crown0;
            if kind == Kind::Spur && crowning > 0.0 {
                // Crowned teeth vary along the face: loft through sections whose teeth are thinned
                // by 2·c·(2z/b − 1)², c at each face, nothing at mid-width.
                let mut sections = vec![json!({"sketch": name})];
                for k in 1..CROWN_SECTIONS {
                    if host.cancelled() {
                        return Err(Failure::Cancelled);
                    }
                    let z = thickness * k as f64 / (CROWN_SECTIONS - 1) as f64;
                    let sk = format!("{name} section {}", k + 1);
                    let section = SpurGear { backlash: g.backlash + crown_thinning(crowning, z, thickness), ..g.clone() };
                    let pts = section.profile().map_err(profile_err)?;
                    host.progress(0.1 + 0.6 * k as f32 / CROWN_SECTIONS as f32, "sketching crowned sections");
                    sketch_profile(host, c.plane, z, &sk, &pts, c.bore)?;
                    sections.push(json!({"sketch": sk}));
                }
                host.progress(0.8, "lofting");
                host.run("solid.loft", json!({"sections": sections, "operation": "new", "body_name": name}))?;
            } else if kind == Kind::Spur {
                host.progress(0.6, "extruding");
                host.run("solid.extrude", json!({"sketch": name, "distance": thickness, "operation": "new", "body_name": name}))?;
            } else {
                // Right hand: the teeth turn right-handed about the axis as they advance along it,
                // which is the sweep's positive twist (right hand about the direction of travel).
                let twist = g.twist(thickness).to_degrees() * if right { 1.0 } else { -1.0 };
                let axis = format!("{name} axis");
                sketch_axis(host, c.plane, &axis, &[("axis".into(), 0.0, thickness)])?;
                host.progress(0.5, "sweeping teeth");
                sweep(host, &name, &axis, "axis", &name, true, json!({"twist": deg(twist)}))?;
                out["hand"] = json!(if right { "right" } else { "left" });
                out["twist_deg"] = json!(twist);
            }
            end_part(host, &c, part, &name, Pitch::Circle(g.circles().pitch), thickness, Placement::ORIGIN)?;
            out["component"] = json!(name);
            out["profile_points"] = json!(pts.len());
            if crown0 > 0.0 {
                out["crowning_mm"] = json!(crown0);
                out["crowning_note"] = json!("each flank is thinned by crowning_mm at both faces, parabolically to nothing at mid-width, lofted through 7 sections");
            }
            merge(&mut out, extra.take());
            host.progress(1.0, "done");
            Ok(out)
        }
        Kind::Herringbone => {
            let beta = helix(params)?;
            let g = cylindrical_gear(params, &c, beta)?;
            let right = hand(params)?;
            let thickness = length(params, "thickness", 20.0)?;
            let pts = g.profile().map_err(profile_err)?;
            check_bore(c.bore, g.circles().root)?;
            let name = format!("Herringbone gear z{} m{} {}deg", g.teeth, g.module, g.helix_angle);
            let name = unique_names(host, &[name])?.remove(0);
            let half = thickness / 2.0;
            // Both halves start from the same profile at mid-width and sweep outwards. Equal
            // twists about their own directions of travel would make one helix; opposite twists
            // make the V. `hand` is the hand of the half on the +normal side.
            let twist = g.twist(half).to_degrees() * if right { 1.0 } else { -1.0 };
            let (upper, lower, axis) = (name.clone(), format!("{name} lower"), format!("{name} axis"));
            host.progress(0.1, "sketching profiles");
            let part = begin_part(host, &name)?;
            sketch_profile(host, c.plane, half, &upper, &pts, c.bore)?;
            sketch_profile(host, c.plane, half, &lower, &pts, c.bore)?;
            sketch_axis(host, c.plane, &axis, &[("up".into(), half, thickness), ("down".into(), half, 0.0)])?;
            host.progress(0.4, "sweeping upper half");
            sweep(host, &upper, &axis, "up", &name, true, json!({"twist": deg(twist)}))?;
            if host.cancelled() {
                return Err(Failure::Cancelled);
            }
            host.progress(0.7, "sweeping lower half");
            sweep(host, &lower, &axis, "down", &name, false, json!({"twist": deg(-twist)}))?;
            end_part(host, &c, part, &name, Pitch::Circle(g.circles().pitch), thickness, Placement::ORIGIN)?;
            host.progress(1.0, "done");
            let mut out = describe(&g, &name);
            merge(&mut out, json!({
                "component": name,
                "upper_hand": if right { "right" } else { "left" },
                "twist_each_half_deg": twist.abs(),
                "profile_points": pts.len(),
                "mating_note": "a mating herringbone gear needs the same helix angle and the opposite hand; herringbone gears need no thrust bearing because the halves cancel",
            }));
            Ok(out)
        }
        Kind::Bevel => {
            let b = BevelGear {
                teeth: int(params, "teeth", 20)?,
                mate_teeth: int(params, "mate_teeth", 20)?,
                module: num(params, "module", 2.0)?,
                pressure_angle: num(params, "pressure_angle", 20.0)?,
                backlash: c.backlash,
                flank_points: c.flank_points,
                face_width: num(params, "face_width", 0.0)?,
            };
            let both = match params.get("build").and_then(Value::as_str).unwrap_or("both") {
                "both" => true,
                "gear" => false,
                _ => return Err(Failure::Input("build", "must be both or gear".into())),
            };
            // The mate: the other gear of the pair, same module and face width.
            let mate = BevelGear { teeth: b.mate_teeth, mate_teeth: b.teeth, face_width: b.face(), ..b.clone() };
            check_bevel_bore(c.bore, &b)?;
            let mate_bore = num(params, "mate_bore", 0.0)?;
            if both {
                check_bevel_bore(mate_bore, &mate).map_err(|f| match f { Failure::Input(_, r) => Failure::Input("mate_bore", r), other => other })?;
            }
            let base = format!("Bevel gear z{}:{} m{}", b.teeth, b.mate_teeth, b.module);
            let mate_base = format!("Bevel gear z{}:{} m{}", mate.teeth, mate.mate_teeth, mate.module);
            let mate_base = if mate_base == base { format!("{base} mate") } else { mate_base };
            let names = unique_names(host, &if both { vec![base, mate_base] } else { vec![base] })?;
            let name = names[0].clone();
            let part = begin_part(host, &name)?;
            let pts = cone_gear(host, &c, &b, &name, 0.0, c.bore)?;
            // The pitch circle at the heel, where the module is given: back_offset below the back face.
            end_part(host, &c, part, &name, Pitch::Circle(b.pitch_radius()), -b.back_offset(), Placement::ORIGIN)?;
            let mut out = json!({
                "body": name,
                "component": name,
                "teeth": b.teeth,
                "mate_teeth": b.mate_teeth,
                "module_mm": b.module,
                "pressure_angle_deg": b.pressure_angle,
                "pitch_angle_deg": b.pitch_angle().to_degrees(),
                "pitch_diameter_mm": 2.0 * b.pitch_radius(),
                "outside_diameter_mm": 2.0 * b.outside_radius(),
                "cone_distance_mm": b.cone_distance(),
                "face_width_mm": b.face(),
                "axial_length_mm": b.axial_length(),
                "apex_distance_mm": b.apex_distance(),
                "profile_points": pts,
                "approximation": "Tredgold's back-cone approximation, the usual way straight bevel teeth are drawn",
            });
            if both {
                // In mesh: shafts at 90°, the cones touching along a common line, a tooth space of
                // the mate facing this gear's tooth.
                let frame = bevel_pair_frame(&b, &mate, 0.0, 0.0, 0.0);
                let mname = names[1].clone();
                host.progress(0.5, "mate");
                let part = begin_part(host, &mname)?;
                cone_gear(host, &c, &mate, &mname, 0.0, mate_bore)?;
                end_part_moved(host, &c, part, &mname, Pitch::Circle(mate.pitch_radius()), -mate.back_offset(), Some(frame_matrix(c.plane, &frame)))?;
                out["mate"] = json!({"body": mname, "component": mname, "teeth": mate.teeth,
                    "pitch_angle_deg": mate.pitch_angle().to_degrees(), "pitch_diameter_mm": 2.0 * mate.pitch_radius(),
                    "outside_diameter_mm": 2.0 * mate.outside_radius(), "apex_distance_mm": mate.apex_distance()});
                out["components"] = json!([name, mname]);
                out["mating_note"] = json!("the mate is placed in mesh: shafts at 90 degrees meeting at the common cone apex");
            } else {
                out["mating_note"] = json!("make the mate with teeth and mate_teeth swapped; the two axes meet at 90 degrees at the cone apex, apex_distance_mm along each gear's axis from its back face");
            }
            host.progress(1.0, "done");
            Ok(out)
        }
        Kind::Rack => {
            let module = num(params, "module", 2.0)?;
            let r = Rack {
                teeth: int(params, "teeth", 20)?,
                module,
                pressure_angle: num(params, "pressure_angle", 20.0)?,
                backlash: c.backlash,
                back: num(params, "back", 2.5 * module)?,
            };
            let thickness = length(params, "thickness", 10.0)?;
            let pinion_teeth = int(params, "pinion_teeth", 16)?;
            let rack_pts = r.profile().map_err(profile_err)?;
            // Check the pinion before any command runs.
            let pinion = if pinion_teeth > 0 {
                let g = r.pinion_with(pinion_teeth, c.flank_points, mods(params)?);
                // Built about its own origin, then placed over the middle rack tooth.
                let pts = g.profile().map_err(profile_err)?;
                let place = r.pinion_placement(&g, r.teeth / 2);
                let bore = num(params, "pinion_bore", 0.0)?;
                check_bore(bore, g.circles().root).map_err(|_| {
                    Failure::Input("pinion_bore", format!("must be 0 (none) or less than {:.3} mm", 1.8 * g.circles().root))
                })?;
                Some((g, pts, place, bore))
            } else {
                None
            };
            let mut names = vec![format!("Rack m{} x{}", r.module, r.teeth)];
            if let Some((g, ..)) = &pinion {
                names.push(format!("Pinion z{} m{}", g.teeth, g.module));
            }
            let names = unique_names(host, &names)?;
            let name = names[0].clone();
            host.progress(0.1, "sketching rack");
            let part = begin_part(host, &name)?;
            sketch_profile(host, c.plane, 0.0, &name, &rack_pts, 0.0)?;
            host.run("solid.extrude", json!({"sketch": name, "distance": thickness, "operation": "new", "body_name": name}))?;
            end_part(host, &c, part, &name, Pitch::Line(r.length()), thickness, Placement::ORIGIN)?;
            let mut out = json!({
                "body": name,
                "component": name,
                "teeth": r.teeth,
                "module_mm": r.module,
                "pressure_angle_deg": r.pressure_angle,
                "circular_pitch_mm": r.pitch(),
                "length_mm": r.length(),
                "pitch_line": "sketch y = 0; tips at y = module, root at y = -1.25 module, back at y = -1.25 module - back",
                "rack_points": rack_pts.len(),
            });
            if let Some((g, pts, place, bore)) = pinion {
                let pname = names[1].clone();
                let centre = place.centre;
                host.progress(0.5, "sketching pinion");
                let part = begin_part(host, &pname)?;
                sketch_profile(host, c.plane, 0.0, &pname, &pts, bore)?;
                host.run("solid.extrude", json!({"sketch": pname, "distance": thickness, "operation": "new", "body_name": pname}))?;
                // A shifted pinion's circle is its reference pitch circle, x × module off the line.
                end_part(host, &c, part, &pname, Pitch::Circle(g.circles().pitch), thickness, place)?;
                let mut p = describe(&g, &pname);
                p["component"] = json!(pname);
                if let Some(o) = p.as_object_mut() {
                    o.remove("centre_distance_note");
                }
                p["centre_in_sketch_mm"] = json!([centre[0], centre[1]]);
                p["rack_travel_per_turn_mm"] = json!(r.pitch() * f64::from(g.teeth));
                p["profile_points"] = json!(pts.len());
                out["pinion"] = p;
                out["mating_note"] = json!("the pinion's pitch circle touches the rack's pitch line; one pinion turn moves the rack rack_travel_per_turn_mm");
            }
            host.progress(1.0, "done");
            Ok(out)
        }
        Kind::Hypoid => {
            let h = Hypoid {
                gear_teeth: int(params, "gear_teeth", 37)?,
                pinion_teeth: int(params, "pinion_teeth", 11)?,
                module: num(params, "module", 2.0)?,
                pressure_angle: num(params, "pressure_angle", 20.0)?,
                spiral_angle: num(params, "spiral_angle", 30.0)?,
                offset: num(params, "offset", 8.0)?,
                backlash: c.backlash,
                flank_points: c.flank_points,
                face_width: num(params, "face_width", 0.0)?,
            };
            let (with_gear, with_pinion) = match params.get("member").and_then(Value::as_str).unwrap_or("pair") {
                "pair" => (true, true),
                "gear" => (true, false),
                "pinion" => (false, true),
                _ => return Err(Failure::Input("member", "must be pair, gear or pinion".into())),
            };
            // `hand` is the pinion's; the gear takes the other hand.
            let pinion_right = match params.get("hand").and_then(Value::as_str).unwrap_or("left") {
                "right" => true,
                "left" => false,
                _ => return Err(Failure::Input("hand", "must be right or left".into())),
            };
            let (gear, pinion) = h.members().map_err(profile_err)?;
            let gear_right = !pinion_right;
            let formate = Formate::new(&gear.bevel, gear.spiral, h.pressure_angle.to_radians(), gear_right).map_err(profile_err)?;
            let pinion_bore = num(params, "pinion_bore", 0.0)?;
            if with_gear {
                check_bevel_bore(c.bore, &gear.bevel)?;
            }
            if with_pinion {
                // Alone, the pinion takes the bore field; in a pair, the pinion bore.
                let bore = if with_gear { pinion_bore } else { c.bore };
                check_bevel_bore(bore, &pinion.bevel).map_err(|f| match f {
                    Failure::Input(_, r) if with_gear => Failure::Input("pinion_bore", r),
                    other => other,
                })?;
            }
            // The pinion's axis crosses the gear's at 90 degrees, offset to the side that suits
            // the hand; the pinion is generated in that place.
            let frame = bevel_pair_frame(&gear.bevel, &pinion.bevel, h.offset * offset_side(gear_right), 0.0, 0.0);
            let made = if with_pinion {
                host.progress(0.05, "generating the pinion from the ring gear");
                let cutter = Cutter { gear: &formate, backlash: c.backlash, extend: 0.3 * gear.bevel.face() };
                Some(generate_pinion(&cutter, h.gear_teeth, &pinion.bevel, &frame, Fineness::PLUGIN).map_err(profile_err)?)
            } else {
                None
            };
            let tag = format!("z{}:{} m{} E{}", h.gear_teeth, h.pinion_teeth, h.module, h.offset);
            let hand = |right: bool| if right { "RH" } else { "LH" };
            let mut wanted = Vec::new();
            if with_gear {
                wanted.push(format!("Hypoid gear {tag} {}", hand(gear_right)));
            }
            if with_pinion {
                wanted.push(format!("Hypoid pinion {tag} {}", hand(pinion_right)));
            }
            let names = unique_names(host, &wanted)?;
            let mut components = Vec::new();
            let mut points = 0;
            if with_gear {
                let name = names[0].clone();
                let part = begin_part(host, &name)?;
                formate_gear(host, &c, &formate, &name, c.bore, c.backlash)?;
                end_part(host, &c, part, &name, Pitch::Circle(gear.bevel.pitch_radius()), -gear.bevel.back_offset(), Placement::ORIGIN)?;
                components.push(name);
            }
            if let Some(made) = &made {
                let name = names[names.len() - 1].clone();
                let part = begin_part(host, &name)?;
                let bore = if with_gear { pinion_bore } else { c.bore };
                points = generated_pinion(host, &c, &pinion.bevel, made, &name, bore)?;
                // In a pair, placed in mesh with the gear: where it was generated.
                let matrix = with_gear.then(|| frame_matrix(c.plane, &frame));
                end_part_moved(host, &c, part, &name, Pitch::Circle(pinion.bevel.pitch_radius()), -pinion.bevel.back_offset(), matrix)?;
                components.push(name);
            }
            host.progress(1.0, "done");
            let facts = |mm: &gear::HypoidMember| {
                json!({
                    "teeth": mm.bevel.teeth,
                    "heel_module_mm": mm.bevel.module,
                    "spiral_angle_deg": mm.spiral.to_degrees(),
                    "pitch_angle_deg": mm.bevel.pitch_angle().to_degrees(),
                    "pitch_diameter_mm": 2.0 * mm.bevel.pitch_radius(),
                    "outside_diameter_mm": 2.0 * mm.bevel.outside_radius(),
                    "cone_distance_mm": mm.bevel.cone_distance(),
                    "axial_length_mm": mm.bevel.axial_length(),
                    "apex_distance_mm": mm.bevel.apex_distance(),
                })
            };
            let mut out = json!({
                "components": components,
                "member": match (with_gear, with_pinion) { (true, true) => "pair", (true, false) => "gear", _ => "pinion" },
                "pinion_hand": hand(pinion_right),
                "gear_hand": hand(gear_right),
                "offset_mm": h.offset,
                "offset_angle_deg": h.offset_angle().to_degrees(),
                "face_width_mm": gear.bevel.face(),
                "ratio": f64::from(h.gear_teeth) / f64::from(h.pinion_teeth),
                "gear": facts(&gear),
                "pinion": facts(&pinion),
                "cutter_radius_mm": formate.cutter_radius,
                "cutter_point_width_mm": formate.point_width,
                "pinion_sections": made.as_ref().map_or(0, |m| m.sections.len()),
                "profile_points": points,
                "method": "ring gear: Formate tooth spaces, each the revolve of a face-mill cutter's straight-sided blades, patterned; pinion: generated from that ring gear by rolling it through the pinion blank in mesh, and lofted through the generated sections",
            });
            if with_gear && with_pinion {
                out["mating_note"] = json!("the pinion is placed in mesh where it was generated: axes crossing at 90 degrees, offset_mm apart");
            } else if with_gear {
                out["mating_note"] = json!("build the pair (member: pair) to have both placed in mesh");
            } else {
                out["mating_note"] = json!("generated against the ring gear of these settings; build that gear with the same settings (member: gear) to mate it");
            }
            Ok(out)
        }
        Kind::Internal => {
            let module = num(params, "module", 2.0)?;
            let g = InternalGear {
                teeth: int(params, "teeth", 60)?,
                module,
                pressure_angle: num(params, "pressure_angle", 20.0)?,
                backlash: c.backlash,
                flank_points: c.flank_points,
                rim: num(params, "rim", 3.0 * module)?,
            };
            let thickness = length(params, "thickness", 10.0)?;
            let pinion_teeth = int(params, "pinion_teeth", 0)?;
            let pts = g.profile(0.0).map_err(profile_err)?;
            let gc = g.circles();
            let name = unique_names(host, &[format!("Internal gear z{} m{}", g.teeth, g.module)])?.remove(0);
            host.progress(0.1, "sketching ring");
            let part = begin_part(host, &name)?;
            // The outer circle and the toothed inner outline: the region between them is the ring.
            sketch_profile(host, c.plane, 0.0, &name, &pts, 2.0 * g.outer_radius())?;
            host.progress(0.6, "extruding");
            host.run("solid.extrude", json!({"sketch": name, "distance": thickness, "operation": "new", "body_name": name}))?;
            end_part(host, &c, part, &name, Pitch::Circle(gc.pitch), thickness, Placement::ORIGIN)?;
            host.progress(1.0, "done");
            let mut warnings = Vec::new();
            if pinion_teeth > 0 && g.teeth < pinion_teeth + g.min_difference() {
                warnings.push(format!(
                    "a {pinion_teeth}-tooth pinion is within {} teeth of this ring: expect tip interference",
                    g.min_difference()
                ));
            }
            if gc.tip < gc.base {
                warnings.push("the ring's tooth tips lie inside the base circle, so their last part is radial, not involute".to_string());
            }
            Ok(json!({
                "body": name,
                "component": name,
                "teeth": g.teeth,
                "module_mm": g.module,
                "pressure_angle_deg": g.pressure_angle,
                "pitch_diameter_mm": 2.0 * gc.pitch,
                "inner_diameter_mm": 2.0 * gc.tip,
                "root_diameter_mm": 2.0 * gc.root,
                "outer_diameter_mm": 2.0 * g.outer_radius(),
                "profile_points": pts.len(),
                "mating_note": "a spur pinion with the same module and pressure angle meshes inside, its centre (ring teeth - pinion teeth) * module / 2 from the ring's centre",
                "warnings": warnings,
            }))
        }
        Kind::Planetary => {
            let module = num(params, "module", 2.0)?;
            let p = Planetary {
                sun_teeth: int(params, "sun_teeth", 12)?,
                planet_teeth: int(params, "planet_teeth", 18)?,
                planets: int(params, "planets", 3)?,
                module,
                pressure_angle: num(params, "pressure_angle", 20.0)?,
                backlash: c.backlash,
                flank_points: c.flank_points,
                rim: num(params, "rim", 3.0 * module)?,
                // Planetary sets take no profile shift: the planets' placement needs standard centre distances.
                mods: Mods {
                    shift: 0.0,
                    root_fillet: num(params, "root_fillet", 0.0)?,
                    tip_relief: num(params, "tip_relief", 0.0)?,
                    relief_length: num(params, "relief_length", 0.0)?,
                },
            };
            let thickness = length(params, "thickness", 10.0)?;
            let (placements, ring_rot) = p.placements().map_err(profile_err)?;
            let (sun, planet, ring) = (
                p.sun_profile().map_err(profile_err)?,
                p.planet_profile().map_err(profile_err)?,
                p.ring().profile(ring_rot).map_err(profile_err)?,
            );
            let (sun_r, planet_r) = p.pitch_radii();
            let sun_bore = num(params, "sun_bore", 0.0)?;
            check_bore(sun_bore, p.carrier_radius() - module * f64::from(p.planet_teeth) / 2.0 - 1.25 * module)
                .map_err(|f| match f { Failure::Input(_, r) => Failure::Input("sun_bore", r), other => other })?;
            let planet_bore = num(params, "planet_bore", 0.0)?;
            check_bore(planet_bore, module * f64::from(p.planet_teeth) / 2.0 - 1.25 * module)
                .map_err(|f| match f { Failure::Input(_, r) => Failure::Input("planet_bore", r), other => other })?;

            let z = p.ring_teeth();
            let tag = format!("z{}/{}/{} m{}", p.sun_teeth, p.planet_teeth, z, module);
            let mut names = vec![format!("Sun {tag}"), format!("Ring {tag}")];
            names.extend((1..=placements.len()).map(|i| format!("Planet {i} {tag}")));
            let names = unique_names(host, &names)?;
            let mut bodies = Vec::new();
            // Each gear: a component of its own, built about its origin, then placed.
            let mut gear = |host: &mut dyn Host, name: &str, pts: &[[f64; 2]], bore: f64, pitch: Pitch, place: Placement| -> Result<(), Failure> {
                let part = begin_part(host, name)?;
                sketch_profile(host, c.plane, 0.0, name, pts, bore)?;
                host.run("solid.extrude", json!({"sketch": name, "distance": thickness, "operation": "new", "body_name": name}))?;
                end_part(host, &c, part, name, pitch, thickness, place)?;
                bodies.push(name.to_string());
                Ok(())
            };
            host.progress(0.05, "sun");
            gear(host, &names[0], &sun, sun_bore, Pitch::Circle(sun_r), Placement::ORIGIN)?;
            let mut centres = Vec::new();
            for (i, place) in placements.iter().enumerate() {
                host.progress(0.1 + 0.6 * i as f32 / placements.len() as f32, "planets");
                gear(host, &names[2 + i], &planet, planet_bore, Pitch::Circle(planet_r), *place)?;
                centres.push(json!([round(place.centre[0]), round(place.centre[1])]));
            }
            host.progress(0.8, "ring");
            // The ring keeps its turn in its outline: it sits on the origin, so it turns about its own axis.
            gear(host, &names[1], &ring, 2.0 * p.ring().outer_radius(), Pitch::Circle(p.ring().circles().pitch), Placement::ORIGIN)?;
            host.progress(1.0, "done");
            let limit = 2.0 / p.pressure_angle.to_radians().sin().powi(2);
            let warnings: Vec<String> = [p.sun_teeth, p.planet_teeth]
                .iter()
                .filter(|&&t| f64::from(t) < limit)
                .map(|t| format!("{t} teeth is below the undercut limit ({limit:.1}): real cut gears would be undercut; these profiles are not"))
                .collect();
            Ok(json!({
                "bodies": bodies.clone(),
                "components": bodies,
                "sun_teeth": p.sun_teeth,
                "planet_teeth": p.planet_teeth,
                "ring_teeth": z,
                "planets": p.planets,
                "module_mm": module,
                "carrier_radius_mm": p.carrier_radius(),
                "planet_centres_mm": centres,
                "ratio_ring_fixed": p.ratio(),
                "ratio_note": "ring held: sun to carrier is ratio_ring_fixed : 1; carrier held: sun to ring is ring/sun teeth, reversed; sun held: ring to carrier is 1 + sun/ring teeth",
                "ring_outer_diameter_mm": 2.0 * p.ring().outer_radius(),
                "warnings": warnings,
            }))
        }
        Kind::Cycloidal => {
            let g = CycloidalGear {
                teeth: int(params, "teeth", 60)?,
                mate_teeth: int(params, "mate_teeth", 10)?,
                module: num(params, "module", 1.0)?,
                backlash: c.backlash,
                flank_points: int(params, "flank_points", 12)?,
            };
            let both = match params.get("build").and_then(Value::as_str).unwrap_or("both") {
                "both" => true,
                "gear" => false,
                _ => return Err(Failure::Input("build", "must be both or gear".into())),
            };
            let thickness = length(params, "thickness", 6.0)?;
            let gear_pts = g.profile().map_err(profile_err)?;
            let mate_pts = g.mate().profile().map_err(profile_err)?;
            let mate_place = g.mate_placement();
            let mate_centre = mate_place.centre;
            check_bore(c.bore, g.root_radius())?;
            let mate_bore = num(params, "mate_bore", 0.0)?;
            check_bore(mate_bore, g.mate().root_radius())
                .map_err(|f| match f { Failure::Input(_, r) => Failure::Input("mate_bore", r), other => other })?;
            let name = format!("Cycloidal gear z{} m{}", g.teeth, g.module);
            let mate_name = format!("Cycloidal gear z{} m{}", g.mate_teeth, g.module);
            let mate_name = if mate_name == name { format!("{mate_name} mate") } else { mate_name };
            let names = unique_names(host, &[name, mate_name])?;
            let (name, mate_name) = (names[0].clone(), names[1].clone());
            host.progress(0.1, "gear");
            let part = begin_part(host, &name)?;
            sketch_profile(host, c.plane, 0.0, &name, &gear_pts, c.bore)?;
            host.run("solid.extrude", json!({"sketch": name, "distance": thickness, "operation": "new", "body_name": name}))?;
            end_part(host, &c, part, &name, Pitch::Circle(g.pitch_radius()), thickness, Placement::ORIGIN)?;
            let mut bodies = vec![name.clone()];
            if both {
                host.progress(0.5, "mate");
                let part = begin_part(host, &mate_name)?;
                sketch_profile(host, c.plane, 0.0, &mate_name, &mate_pts, mate_bore)?;
                host.run("solid.extrude", json!({"sketch": mate_name, "distance": thickness, "operation": "new", "body_name": mate_name}))?;
                end_part(host, &c, part, &mate_name, Pitch::Circle(g.mate().pitch_radius()), thickness, mate_place)?;
                bodies.push(mate_name);
            }
            host.progress(1.0, "done");
            Ok(json!({
                "bodies": bodies.clone(),
                "components": bodies,
                "teeth": g.teeth,
                "mate_teeth": g.mate_teeth,
                "module_mm": g.module,
                "pitch_diameter_mm": 2.0 * g.pitch_radius(),
                "tip_diameter_mm": 2.0 * g.tip_radius(),
                "root_diameter_mm": 2.0 * g.root_radius(),
                "mate_pitch_diameter_mm": 2.0 * g.mate().pitch_radius(),
                "mate_tip_diameter_mm": 2.0 * g.mate().tip_radius(),
                "centre_distance_mm": mate_centre[0],
                "ratio": f64::from(g.teeth) / f64::from(g.mate_teeth),
                "profile_points": gear_pts.len(),
                "mating_note": "cycloidal teeth are drawn for one mate: they run correctly only with that tooth count and exactly at centre_distance_mm (the mate is placed there on +x)",
            }))
        }
        Kind::CycloidalDrive => {
            let d = CycloidalDrive {
                pins: int(params, "pins", 12)?,
                pin_circle: num(params, "pin_circle_diameter", 60.0)? / 2.0,
                pin_radius: num(params, "pin_diameter", 6.0)? / 2.0,
                eccentricity: num(params, "eccentricity", 1.5)?,
                lobe_points: int(params, "lobe_points", 60)?,
            };
            let thickness = length(params, "thickness", 8.0)?;
            let wall = length(params, "housing_wall", 5.0)?;
            let disc = d.disc().map_err(profile_err)?;
            let bore = d.housing_bore().map_err(profile_err)?;
            let e = d.eccentricity;
            // The disc's smallest radius about its own centre bounds what can be cut from it.
            let inner = disc.iter().map(|p| p[0].hypot(p[1])).fold(f64::MAX, f64::min);
            let disc_bore = num(params, "disc_bore", 0.0)?;
            if !(disc_bore >= 0.0 && disc_bore < 2.0 * inner - 4.0) {
                return Err(Failure::Input("disc_bore", format!("must be 0 (none) or less than {:.3} mm", 2.0 * inner - 4.0)));
            }
            let holes = int(params, "output_holes", 0)?;
            let out_pin = num(params, "output_pin_diameter", 5.0)?;
            let out_circle = num(params, "output_circle_diameter", (disc_bore / 2.0 + inner) / 1.0)? / 2.0;
            let hole_d = out_pin + 2.0 * e;
            if holes > 0 {
                if holes > 24 {
                    return Err(Failure::Input("output_holes", "must be 0..=24".into()));
                }
                if !(out_pin > 0.0) {
                    return Err(Failure::Input("output_pin_diameter", "must be more than 0".into()));
                }
                let fits = out_circle - hole_d / 2.0 > disc_bore / 2.0 + 1.0
                    && out_circle + hole_d / 2.0 < inner - 1.0
                    && 2.0 * out_circle * (PI / f64::from(holes)).sin() > hole_d + 1.0;
                if !fits {
                    return Err(Failure::Input(
                        "output_holes",
                        format!("{holes} holes of {hole_d:.3} mm (output pin + 2 × eccentricity) do not fit on a {:.3} mm circle in this disc", 2.0 * out_circle),
                    ));
                }
            }
            let tag = format!("{} pins", d.pins);
            let names = unique_names(host, &[format!("Cycloid disc {tag}"), format!("Pin housing {tag}")])?;
            let (disc_name, housing_name) = (names[0].clone(), names[1].clone());
            host.progress(0.1, "disc");
            // The disc is built about its own centre, then placed on the eccentric at (e, 0).
            let disc_pts = disc.clone();
            let part = begin_part(host, &disc_name)?;
            host.run("sketch.create", json!({"plane": c.plane, "name": disc_name}))?;
            let pts: Vec<Value> = disc_pts.iter().map(|p| json!([round(p[0]), round(p[1])])).collect();
            host.run("sketch.line", json!({"points": pts, "closed": true}))?;
            if disc_bore > 0.0 {
                host.run("sketch.circle.center", json!({"center": [0.0, 0.0], "diameter": disc_bore}))?;
            }
            // Output holes on a circle about the disc's own centre.
            for k in 0..holes {
                let a = 2.0 * PI * f64::from(k) / f64::from(holes);
                host.run("sketch.circle.center", json!({"center": [round(out_circle * a.cos()), round(out_circle * a.sin())], "diameter": round(hole_d)}))?;
            }
            host.run("sketch.finish", json!({}))?;
            if host.cancelled() {
                return Err(Failure::Cancelled);
            }
            host.run("solid.extrude", json!({"sketch": disc_name, "distance": thickness, "operation": "new", "body_name": disc_name}))?;
            end_part(host, &c, part, &disc_name, Pitch::None, 0.0, Placement { centre: [e, 0.0], turn: 0.0 })?;
            host.progress(0.6, "housing");
            let part = begin_part(host, &housing_name)?;
            sketch_profile(host, c.plane, 0.0, &housing_name, &bore, 2.0 * (d.pin_circle + wall))?;
            host.run("solid.extrude", json!({"sketch": housing_name, "distance": thickness, "operation": "new", "body_name": housing_name}))?;
            end_part(host, &c, part, &housing_name, Pitch::None, 0.0, Placement::ORIGIN)?;
            host.progress(1.0, "done");
            let output = if holes > 0 {
                json!({"holes": holes, "hole_diameter_mm": hole_d, "pin_diameter_mm": out_pin, "circle_diameter_mm": 2.0 * out_circle,
                       "note": "output pins sit on a carrier centred on the drive's axis, on this circle; each orbits inside its hole"})
            } else {
                Value::Null
            };
            Ok(json!({
                "bodies": [disc_name.clone(), housing_name.clone()],
                "components": [disc_name, housing_name],
                "pins": d.pins,
                "lobes": d.pins - 1,
                "ratio": d.ratio(),
                "ratio_note": "one input (eccentric) turn moves the disc back by one lobe: ratio : 1, disc turning opposite to the input",
                "eccentricity_mm": e,
                "disc_centre_mm": [e, 0.0],
                "disc_min_radius_mm": inner,
                "pin_circle_diameter_mm": 2.0 * d.pin_circle,
                "housing_outer_diameter_mm": 2.0 * (d.pin_circle + wall),
                "output": output,
                "profile_points": disc_pts.len(),
                "assembly_note": "the disc is placed as it sits with the eccentric pointing along +x; the input shaft is on the housing's axis",
            }))
        }
        Kind::Worm => {
            let w = worm(params, &c)?;
            let right = hand(params)?;
            let wc = w.circles();
            check_bore(c.bore, wc.root)?;
            let lead = w.lead();
            let len = length(params, "length", 6.0 * PI * w.module)?;
            let turns = len / lead;
            if turns > 40.0 {
                return Err(Failure::Input("length", format!("must be at most 40 turns of the thread ({:.1} mm)", 40.0 * lead)));
            }
            let sign = if right { 1.0 } else { -1.0 };
            // A sweep twists at most four turns: build longer worms from joined sections.
            let sections = (turns / 3.5).ceil().max(1.0) as usize;
            let seg = len / sections as f64;
            let seg_twist = sign * 2.0 * PI * seg / lead;
            let name = format!("Worm m{} x{} {}", w.module, w.starts, if right { "RH" } else { "LH" });
            // The first section's profile must work before anything is built.
            w.section(0.0).map_err(profile_err)?;
            let name = unique_names(host, &[name])?.remove(0);
            let axis = format!("{name} axis");
            let segments: Vec<(String, f64, f64)> =
                (0..sections).map(|k| (format!("s{k}"), seg * k as f64, seg * (k + 1) as f64)).collect();
            host.progress(0.05, "sketching thread sections");
            let part = begin_part(host, &name)?;
            let mut points = 0;
            let mut profiles = Vec::with_capacity(sections);
            for k in 0..sections {
                let pts = w.section(seg_twist * k as f64).map_err(profile_err)?;
                points = pts.len();
                let sk = if k == 0 { name.clone() } else { format!("{name} section {}", k + 1) };
                sketch_profile(host, c.plane, seg * k as f64, &sk, &pts, c.bore)?;
                profiles.push(sk);
            }
            sketch_axis(host, c.plane, &axis, &segments)?;
            for (k, sk) in profiles.iter().enumerate() {
                host.progress(0.2 + 0.8 * k as f32 / sections as f32, "sweeping thread");
                sweep(host, sk, &axis, &segments[k].0, &name, k == 0, json!({"twist": deg(seg_twist.to_degrees())}))?;
                if host.cancelled() {
                    return Err(Failure::Cancelled);
                }
            }
            end_part(host, &c, part, &name, Pitch::None, 0.0, Placement::ORIGIN)?;
            host.progress(1.0, "done");
            Ok(json!({
                "body": name,
                "component": name,
                "starts": w.starts,
                "hand": if right { "right" } else { "left" },
                "axial_module_mm": w.module,
                "axial_pitch_mm": PI * w.module,
                "lead_mm": lead,
                "lead_angle_deg": w.lead_angle().to_degrees(),
                "pitch_diameter_mm": 2.0 * wc.pitch,
                "tip_diameter_mm": 2.0 * wc.tip,
                "root_diameter_mm": 2.0 * wc.root,
                "length_mm": len,
                "sections": sections,
                "profile_points": points,
                "mating_note": match w.check_wheel() {
                    Ok(()) => "make the wheel with the worm-wheel entry using the same module, starts, diameter factor, pressure angle and hand".to_owned(),
                    Err((_, why)) => format!("no worm wheel can be made for this worm: the diameter factor {why}"),
                },
            }))
        }
    }
}

/// A cone gear: the heel profile swept towards the apex while it shrinks (and turns by
/// `twist_deg`, for spiral teeth); then the bore, cut through this body only. Returns the
/// profile's point count.
/// A cone gear's bore must clear the toe's root too (the section's smallest radius, shrunk).
fn check_bevel_bore(bore: f64, b: &BevelGear) -> Result<(), Failure> {
    let pts = b.profile().map_err(profile_err)?;
    let root = pts.iter().map(|p| p[0].hypot(p[1])).fold(f64::MAX, f64::min);
    check_bore(bore, root * b.toe_scale())
}

fn cone_gear(host: &mut dyn Host, c: &Common, b: &BevelGear, name: &str, twist_deg: f64, bore: f64) -> Result<usize, Failure> {
    let pts = b.profile().map_err(profile_err)?;
    check_bevel_bore(bore, b)?;
    let axis = format!("{name} axis");
    let len = b.axial_length();
    host.progress(0.1, "sketching heel profile");
    sketch_profile(host, c.plane, 0.0, name, &pts, 0.0)?;
    sketch_axis(host, c.plane, &axis, &[("axis".into(), 0.0, len)])?;
    host.progress(0.4, "sweeping teeth towards the apex");
    let mut opts = json!({"scale": round(b.toe_scale()).to_string()});
    if twist_deg != 0.0 {
        opts["twist"] = json!(deg(twist_deg));
    }
    sweep(host, name, &axis, "axis", name, true, opts)?;
    trim_and_bore(host, c, b, name, bore)?;
    Ok(pts.len())
}

/// Trims a cone gear's heel to the back cone and its toe to the front cone (revolving both
/// regions about a construction line on the gear axis, cutting this body only), then bores it.
fn trim_and_bore(host: &mut dyn Host, c: &Common, b: &BevelGear, name: &str, bore: f64) -> Result<(), Failure> {
    let len = b.axial_length();
    host.progress(0.7, "trimming to the back and front cones");
    let trim = format!("{name} cones");
    host.run("sketch.create", json!({"plane": path_plane(c.plane), "name": trim}))?;
    host.run("sketch.line", json!({"points": [axis_point(c.plane, 0.0), axis_point(c.plane, len)], "construction": true, "ids": ["axis"]}))?;
    for region in b.trims() {
        let pts: Vec<Value> = region.iter().map(|p| meridian_point(c.plane, p[0], p[1])).collect();
        host.run("sketch.line", json!({"points": pts, "closed": true}))?;
    }
    host.run("sketch.finish", json!({}))?;
    host.run("solid.revolve", json!({"sketch": trim, "axis": "axis", "operation": "cut", "targets": [name]}))?;
    bore_through(host, c, name, len, bore)
}

fn bore_through(host: &mut dyn Host, c: &Common, name: &str, len: f64, bore: f64) -> Result<(), Failure> {
    if bore > 0.0 {
        host.progress(0.9, "boring");
        let sketch = format!("{name} bore");
        host.run("sketch.create", json!({"plane": c.plane, "name": sketch}))?;
        host.run("sketch.circle.center", json!({"center": [0, 0], "diameter": bore}))?;
        host.run("sketch.finish", json!({}))?;
        host.run("solid.extrude", json!({"sketch": sketch, "distance": round(len), "operation": "cut", "targets": [name]}))?;
    }
    Ok(())
}

/// A point or direction of a part's own frame (x, y in its sketch plane, z along the normal) in
/// its component's coordinates.
fn in_component(plane: &str, p: [f64; 3]) -> [f64; 3] {
    let b = plane_axes(plane);
    [0, 1, 2].map(|i| p[0] * b[0][i] + p[1] * b[1][i] + p[2] * b[2][i])
}

fn rounded3(p: [f64; 3]) -> Value {
    json!([round(p[0]), round(p[1]), round(p[2])])
}

/// A hypoid ring gear with Formate tooth spaces: the blank turned from its meridian, one tooth
/// space cut by revolving the cutter's blade section about the cutter's axis (`backlash` mm
/// wider than the slot), and that cut patterned round the gear.
fn formate_gear(host: &mut dyn Host, c: &Common, f: &Formate, name: &str, bore: f64, backlash: f64) -> Result<(), Failure> {
    let b = &f.gear;
    check_bevel_bore(bore, b)?;
    let len = b.axial_length();
    host.progress(0.1, "turning the blank");
    host.run("sketch.create", json!({"plane": path_plane(c.plane), "name": name}))?;
    host.run("sketch.line", json!({"points": [axis_point(c.plane, 0.0), axis_point(c.plane, len)], "construction": true, "ids": ["axis"]}))?;
    let blank: Vec<Value> = f.blank().iter().map(|p| meridian_point(c.plane, p[0], p[1])).collect();
    host.run("sketch.line", json!({"points": blank, "closed": true}))?;
    host.run("sketch.finish", json!({}))?;
    host.run("solid.revolve", json!({"sketch": name, "axis": "axis", "operation": "new", "body_name": name}))?;
    host.progress(0.3, "cutting a tooth space");
    let space = format!("{name} tooth space");
    let plane = json!({
        "origin": rounded3(in_component(c.plane, f.centre)),
        "x_dir": rounded3(in_component(c.plane, f.towards)),
        "y_dir": rounded3(in_component(c.plane, f.axis)),
    });
    host.run("sketch.create", json!({"plane": plane, "frame": "component", "name": space}))?;
    let h = f.blade_height;
    host.run("sketch.line", json!({"points": [[0.0, round(-h)], [0.0, round(2.0 * h)]], "construction": true, "ids": ["cutter"]}))?;
    let slot: Vec<Value> = f.slot(backlash).iter().map(|p| json!([round(p[0]), round(p[1])])).collect();
    host.run("sketch.line", json!({"points": slot, "closed": true}))?;
    host.run("sketch.finish", json!({}))?;
    host.run(
        "solid.revolve",
        json!({"sketch": space, "axis": "cutter", "angle": deg((2.0 * f.half_sweep).to_degrees()), "direction": "symmetric", "operation": "cut", "targets": [name], "name": space}),
    )?;
    host.progress(0.5, "patterning the tooth spaces");
    let normal = in_component(c.plane, [0.0, 0.0, 1.0]);
    host.run("solid.pattern.circular", json!({"features": [space], "axis": {"origin": [0.0, 0.0, 0.0], "dir": rounded3(normal)}, "count": b.teeth}))?;
    bore_through(host, c, name, len, bore)
}

/// A pinion generated from its ring gear: its sections lofted, trimmed to its cones and bored.
fn generated_pinion(host: &mut dyn Host, c: &Common, b: &BevelGear, made: &Generated, name: &str, bore: f64) -> Result<usize, Failure> {
    check_bevel_bore(bore, b)?;
    host.progress(0.6, "sketching the generated sections");
    let mut sections = Vec::with_capacity(made.sections.len());
    for (k, (z, pts)) in made.heights.iter().zip(&made.sections).enumerate() {
        let sketch = format!("{name} section {}", k + 1);
        let mut args = json!({"plane": c.plane, "name": sketch});
        if *z != 0.0 {
            args["offset"] = json!(round(*z));
        }
        host.run("sketch.create", args)?;
        let pts: Vec<Value> = pts.iter().map(|p| json!([round(p[0]), round(p[1])])).collect();
        host.run("sketch.line", json!({"points": pts, "closed": true}))?;
        host.run("sketch.finish", json!({}))?;
        sections.push(json!({"sketch": sketch}));
    }
    host.progress(0.65, "lofting the pinion");
    host.run("solid.loft", json!({"sections": sections, "operation": "new", "body_name": name}))?;
    trim_and_bore(host, c, b, name, bore)?;
    Ok(made.sections[0].len())
}

fn worm(params: &Value, c: &Common) -> Result<Worm, Failure> {
    let w = Worm {
        starts: int(params, "starts", 1)?,
        module: num(params, "module", 2.0)?,
        diameter_factor: num(params, "diameter_factor", 10.0)?,
        pressure_angle: num(params, "pressure_angle", 20.0)?,
        backlash: c.backlash,
        flank_points: c.flank_points,
    };
    w.validate().map_err(profile_err)?;
    Ok(w)
}

fn merge(out: &mut Value, extra: Value) {
    if let (Some(o), Value::Object(e)) = (out.as_object_mut(), extra) {
        o.extend(e);
    }
}

/// Micrometre precision keeps the JSON small.
fn round(x: f64) -> f64 {
    // `+ 0.0` turns -0.0 into 0.0.
    (x * 1e6).round() / 1e6 + 0.0
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "command-plugin", path: "wit" });

    use super::{Failure, Host};
    use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
    use craft::plugin::{commands, control, log};
    use serde_json::Value;

    struct Wasm;
    impl Host for Wasm {
        fn run(&mut self, command: &str, args: Value) -> Result<Value, Failure> {
            match commands::run(command, &args.to_string()) {
                Ok(text) => Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
                Err(e) => Err(Failure::Command(command.to_string(), format!("{e:?}"))),
            }
        }
        fn progress(&mut self, fraction: f32, message: &str) {
            control::progress(fraction, message);
        }
        fn cancelled(&mut self) -> bool {
            control::cancelled()
        }
    }

    struct Plugin;
    impl exports::craft::plugin::entry::Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value = serde_json::from_str(&params).map_err(|e| {
                PluginError::InvalidInput(FieldFailure { field: "params".into(), reason: e.to_string() })
            })?;
            match super::run_entry(&mut Wasm, &entry, &params) {
                Ok(v) => Ok(v.to_string()),
                Err(Failure::Input(field, reason)) => {
                    Err(PluginError::InvalidInput(FieldFailure { field: field.into(), reason }))
                }
                Err(Failure::Command(command, reason)) => {
                    log::log(log::Level::Error, &format!("{command} failed: {reason}"));
                    Err(PluginError::CommandFailed(CommandFailure { command, reason }))
                }
                Err(Failure::Cancelled) => Err(PluginError::Cancelled),
            }
        }
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake(Vec<(String, Value)>);
    impl Host for Fake {
        fn run(&mut self, command: &str, args: Value) -> Result<Value, Failure> {
            self.0.push((command.into(), args));
            // Like SolidCraft: a new component in component 7 (the active one), with its own
            // id and placement.
            if command == "component.create" {
                let n = self.0.iter().filter(|(c, _)| c == "component.create").count() as u64;
                return Ok(json!({"component": 100 + n, "parent": 7, "occurrence": 200 + n, "grounded": false}));
            }
            Ok(json!({}))
        }
        fn progress(&mut self, _: f32, _: &str) {}
        fn cancelled(&mut self) -> bool {
            false
        }
    }

    #[test]
    fn issues_sketch_then_extrude() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Spur, &json!({"teeth": 24, "module": 1.5, "bore": 8, "thickness": 6})).unwrap();
        strip(&mut h);
        let cmds: Vec<&str> = h.0.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(cmds, ["sketch.create", "sketch.line", "sketch.circle.center", "sketch.finish", "solid.extrude"]);
        assert_eq!(h.0[1].1["closed"], json!(true));
        assert_eq!(out["pitch_diameter_mm"], json!(36.0));
        assert_eq!(h.0[4].1["distance"], json!(6.0));
    }

    #[test]
    fn bad_input_issues_no_commands() {
        for p in [json!({"teeth": 3}), json!({"plane": "QQ"}), json!({"bore": 1000}), json!({"thickness": -1}), json!({"module": "x"})] {
            let mut h = Fake::default();
            assert!(build(&mut h, Kind::Spur, &p).is_err(), "{p}");
            assert!(h.0.is_empty());
        }
    }

    #[test]
    fn helical_sweeps_along_the_axis_with_twist() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Helical, &json!({"teeth": 20, "module": 2, "helix_angle": 30, "thickness": 12})).unwrap();
        strip(&mut h);
        let cmds: Vec<&str> = h.0.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(cmds, ["sketch.create", "sketch.line", "sketch.finish", "sketch.create", "sketch.line", "sketch.finish", "solid.sweep"]);
        // XY profile: path drawn on XZ, where world +Z is sketch -y.
        assert_eq!(h.0[3].1["plane"], json!("XZ"));
        assert_eq!(h.0[4].1["points"], json!([[0.0, 0.0], [0.0, -12.0]]));
        let sweep = &h.0[6].1;
        assert_eq!(sweep["sketch"], h.0[0].1["name"]);
        assert_eq!(sweep["path_sketch"], h.0[3].1["name"]);
        let r = 20.0 / 30f64.to_radians().cos();
        let want = (12.0 * 30f64.to_radians().tan() / r).to_degrees();
        assert!((out["twist_deg"].as_f64().unwrap() - want).abs() < 1e-9);
        assert_eq!(sweep["twist"], json!(format!("{want:.6} deg")));

        let mut h = Fake::default();
        let out = build(&mut h, Kind::Helical, &json!({"hand": "left", "plane": "YZ", "thickness": 12})).unwrap();
        strip(&mut h);
        assert!(out["twist_deg"].as_f64().unwrap() < 0.0);
        assert_eq!(h.0[4].1["points"], json!([[0.0, 0.0], [12.0, 0.0]]));
    }

    #[test]
    fn helical_refuses_bad_helix_and_hand() {
        for p in [json!({"helix_angle": 0}), json!({"helix_angle": 50}), json!({"hand": "up"})] {
            let mut h = Fake::default();
            assert!(build(&mut h, Kind::Helical, &p).is_err(), "{p}");
            assert!(h.0.is_empty());
        }
    }

    /// Leaves only the geometry commands: what the older tests check.
    fn strip(h: &mut Fake) {
        h.0.retain(|(c, _)| !c.starts_with("component.") && c != "occurrence.move" && c != "document.inspect");
    }

    fn names(h: &Fake) -> Vec<&str> {
        h.0.iter().map(|(c, _)| c.as_str()).collect()
    }

    #[test]
    fn herringbone_sweeps_both_halves_out_from_the_middle_with_opposite_twists() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Herringbone, &json!({"thickness": 20, "helix_angle": 30, "bore": 6})).unwrap();
        strip(&mut h);
        assert_eq!(
            names(&h),
            [
                "sketch.create", "sketch.line", "sketch.circle.center", "sketch.finish",
                "sketch.create", "sketch.line", "sketch.circle.center", "sketch.finish",
                "sketch.create", "sketch.line", "sketch.line", "sketch.finish",
                "solid.sweep", "solid.sweep",
            ]
        );
        assert_eq!(h.0[0].1["offset"], json!(10.0));
        assert_eq!(h.0[4].1["offset"], json!(10.0));
        assert_eq!(h.0[9].1["points"], json!([[0.0, -10.0], [0.0, -20.0]]));
        assert_eq!(h.0[10].1["points"], json!([[0.0, -10.0], [0.0, 0.0]]));
        let (up, down) = (&h.0[12].1, &h.0[13].1);
        assert_eq!((up["operation"].clone(), down["operation"].clone()), (json!("new"), json!("join")));
        assert_eq!(down["targets"], json!([up["body_name"].clone()]));
        assert_ne!(up["sketch"], down["sketch"]);
        let t = out["twist_each_half_deg"].as_f64().unwrap();
        assert_eq!(up["twist"], json!(format!("{t:.6} deg")));
        assert_eq!(down["twist"], json!(format!("{:.6} deg", -t)));
    }

    #[test]
    fn bevel_sweeps_towards_the_apex_and_bores_only_itself() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Bevel, &json!({"teeth": 20, "mate_teeth": 40, "bore": 8, "build": "gear"})).unwrap();
        strip(&mut h);
        assert_eq!(
            names(&h),
            [
                "sketch.create", "sketch.line", "sketch.finish",
                "sketch.create", "sketch.line", "sketch.finish",
                "solid.sweep",
                // Trimmed to the back and front cones: an axis line, two regions, a revolve cut.
                "sketch.create", "sketch.line", "sketch.line", "sketch.line", "sketch.finish", "solid.revolve",
                "sketch.create", "sketch.circle.center", "sketch.finish", "solid.extrude",
            ]
        );
        let revolve = &h.0[12].1;
        assert_eq!((revolve["operation"].clone(), revolve["axis"].clone(), revolve["targets"].clone()), (json!("cut"), json!("axis"), json!([out["body"].clone()])));
        assert_eq!(h.0[8].1["construction"], json!(true));
        // From the back face (at the heel's root circle) towards the apex.
        let b = BevelGear { teeth: 20, mate_teeth: 40, module: 2.0, pressure_angle: 20.0, backlash: 0.0, flank_points: 8, face_width: 0.0 };
        assert_eq!(h.0[6].1["scale"], json!(round(b.toe_scale()).to_string()));
        assert!(h.0[6].1.get("twist").is_none());
        let cut = &h.0[16].1;
        assert_eq!((cut["operation"].clone(), cut["targets"].clone()), (json!("cut"), json!([out["body"].clone()])));
        assert!((out["pitch_angle_deg"].as_f64().unwrap() - 0.5f64.atan().to_degrees()).abs() < 1e-9);
        // The mate is the other half of the 90-degree pair.
        let mut h2 = Fake::default();
        let mate = build(&mut h2, Kind::Bevel, &json!({"teeth": 40, "mate_teeth": 20, "build": "gear"})).unwrap();
        strip(&mut h2);
        let sum = out["pitch_angle_deg"].as_f64().unwrap() + mate["pitch_angle_deg"].as_f64().unwrap();
        assert!((sum - 90.0).abs() < 1e-9);
        assert!((out["cone_distance_mm"].as_f64().unwrap() - mate["cone_distance_mm"].as_f64().unwrap()).abs() < 1e-9);
    }

    #[test]
    fn long_worms_are_joined_sections_that_line_up() {
        let mut h = Fake::default();
        // 10 turns of a single-start m2 worm: three sections of 3.33 turns.
        let lead = PI * 2.0;
        let out = build(&mut h, Kind::Worm, &json!({"length": 10.0 * lead})).unwrap();
        strip(&mut h);
        assert_eq!(out["sections"], json!(3));
        let sweeps: Vec<&Value> = h.0.iter().filter(|(c, _)| c == "solid.sweep").map(|(_, a)| a).collect();
        assert_eq!(sweeps.len(), 3);
        assert_eq!(sweeps[0]["operation"], json!("new"));
        assert!(sweeps[1..].iter().all(|s| s["operation"] == json!("join")));
        let twist: f64 = sweeps[0]["twist"].as_str().unwrap().trim_end_matches(" deg").parse().unwrap();
        assert!((twist - 1200.0).abs() < 1e-6);
        // Each section's sketch starts where the previous sweep ended, turned by its twist.
        let creates: Vec<&Value> = h.0.iter().filter(|(c, a)| c == "sketch.create" && a["plane"] == json!("XY")).map(|(_, a)| a).collect();
        assert_eq!(creates.len(), 3);
        assert!((creates[2]["offset"].as_f64().unwrap() - 2.0 * 10.0 * lead / 3.0).abs() < 1e-5);
        let lines: Vec<&Value> = h.0.iter().filter(|(c, a)| c == "sketch.line" && a["closed"] == json!(true)).map(|(_, a)| a).collect();
        let first_angle = |v: &Value| v["points"][0][1].as_f64().unwrap().atan2(v["points"][0][0].as_f64().unwrap());
        let turned = (first_angle(lines[1]) - first_angle(lines[0])).rem_euclid(2.0 * PI);
        assert!((turned - 1200f64.to_radians().rem_euclid(2.0 * PI)).abs() < 1e-5);

        let mut h = Fake::default();
        assert!(build(&mut h, Kind::Worm, &json!({"length": 41.0 * lead})).is_err());
        assert!(h.0.is_empty());
    }

    #[test]
    fn worm_wheel_is_a_helical_gear_at_the_worm_lead_angle() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::WormWheel, &json!({"teeth": 30, "starts": 2, "diameter_factor": 10})).unwrap();
        strip(&mut h);
        assert_eq!(names(&h).last(), Some(&"solid.sweep"));
        assert!((out["helix_angle_deg"].as_f64().unwrap() - 0.2f64.atan().to_degrees()).abs() < 1e-9);
        assert!((out["pitch_diameter_mm"].as_f64().unwrap() - 60.0).abs() < 1e-9);
        assert!((out["centre_distance_mm"].as_f64().unwrap() - 40.0).abs() < 1e-9);
        assert_eq!(out["ratio"], json!(15.0));
    }

    #[test]
    fn worm_wheel_lead_angle_limit_names_the_inputs() {
        // 6 starts on q = 5 is a valid worm (lead angle 50.2 degrees), but its wheel would be a
        // helical gear past 45 degrees: the error names the diameter factor, before any geometry.
        let mut h = Fake::default();
        let wheel = build(&mut h, Kind::WormWheel, &json!({"starts": 6, "diameter_factor": 5}));
        match wheel {
            Err(Failure::Input("diameter_factor", why)) => assert!(why.contains("at least 6") && why.contains("at most 5 starts"), "{why}"),
            other => panic!("{other:?}"),
        }
        assert!(h.0.is_empty(), "{:?}", h.0);
        // The worm builds, and its reply says that no wheel can be made for it.
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Worm, &json!({"starts": 6, "diameter_factor": 5})).unwrap();
        let note = out["mating_note"].as_str().unwrap();
        assert!(note.starts_with("no worm wheel") && note.contains("at least 6"), "{note}");
        // At the limit, q = starts, the wheel is a 45 degree helical gear.
        let mut h = Fake::default();
        let out = build(&mut h, Kind::WormWheel, &json!({"starts": 6, "diameter_factor": 6})).unwrap();
        assert!((out["helix_angle_deg"].as_f64().unwrap() - 45.0).abs() < 1e-9);
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Worm, &json!({"starts": 6, "diameter_factor": 6})).unwrap();
        assert!(out["mating_note"].as_str().unwrap().starts_with("make the wheel"));
    }

    #[test]
    fn rack_builds_the_bar_and_a_meshing_pinion() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Rack, &json!({"teeth": 12, "pinion_teeth": 18, "pinion_bore": 6, "thickness": 8})).unwrap();
        strip(&mut h);
        assert_eq!(
            names(&h),
            [
                "sketch.create", "sketch.line", "sketch.finish", "solid.extrude",
                "sketch.create", "sketch.line", "sketch.circle.center", "sketch.finish", "solid.extrude",
            ]
        );
        assert_eq!(h.0[3].1["body_name"], out["body"]);
        assert_eq!(h.0[8].1["body_name"], out["pinion"]["body"]);
        assert_eq!(h.0[8].1["operation"], json!("new"));
        // The pinion sits over rack tooth 6, its centre one pitch radius above the pitch line.
        let centre = [6.5 * 2.0 * PI, 18.0];
        // The pinion is built about its own origin (bore there) and moved into mesh afterwards.
        assert_eq!(h.0[6].1["center"], json!([0.0, 0.0]));
        assert_eq!(out["pinion"]["centre_in_sketch_mm"], json!([centre[0], centre[1]]));
        assert!((out["pinion"]["rack_travel_per_turn_mm"].as_f64().unwrap() - 36.0 * PI).abs() < 1e-9);

        let mut h = Fake::default();
        let out = build(&mut h, Kind::Rack, &json!({"pinion_teeth": 0})).unwrap();
        strip(&mut h);
        assert_eq!(names(&h), ["sketch.create", "sketch.line", "sketch.finish", "solid.extrude"]);
        assert!(out.get("pinion").is_none());
    }

    #[test]
    fn rack_refuses_bad_input_before_any_command() {
        for p in [json!({"teeth": 0}), json!({"pinion_teeth": 3}), json!({"pinion_bore": 100}), json!({"back": -1})] {
            let mut h = Fake::default();
            assert!(build(&mut h, Kind::Rack, &p).is_err(), "{p}");
            assert!(h.0.is_empty(), "{p}");
        }
    }

    #[test]
    fn a_hypoid_gear_is_a_formate_blank_and_its_pinion_a_generated_loft() {
        let mut hg = Fake::default();
        let g = build(&mut hg, Kind::Hypoid, &json!({"member": "gear", "bore": 10})).unwrap();
        strip(&mut hg);
        // The blank turned, one tooth space revolved out about the cutter's axis, patterned.
        let revolves: Vec<&Value> = hg.0.iter().filter(|(c, _)| c == "solid.revolve").map(|(_, a)| a).collect();
        assert_eq!(revolves.len(), 2);
        assert_eq!((revolves[0]["operation"].clone(), revolves[1]["operation"].clone()), (json!("new"), json!("cut")));
        assert_eq!(revolves[1]["direction"], json!("symmetric"));
        assert_eq!(revolves[1]["axis"], json!("cutter"));
        let space = hg.0.iter().find(|(c, a)| c == "sketch.create" && a["name"] == revolves[1]["sketch"]).map(|(_, a)| a).unwrap();
        assert_eq!(space["frame"], json!("component"));
        for k in ["origin", "x_dir", "y_dir"] {
            assert_eq!(space["plane"][k].as_array().unwrap().len(), 3, "{k}");
        }
        let pattern = hg.0.iter().find(|(c, _)| c == "solid.pattern.circular").map(|(_, a)| a).unwrap();
        assert_eq!(pattern["count"], json!(37));
        assert_eq!(pattern["features"], json!([revolves[1]["name"]]));
        assert_eq!(pattern["axis"]["dir"], json!([0.0, 0.0, 1.0]));
        assert_eq!(names(&hg).last(), Some(&"solid.extrude"), "bore cut");
        assert!(hg.0.iter().all(|(c, _)| c != "solid.sweep"));

        let mut hp = Fake::default();
        let p = build(&mut hp, Kind::Hypoid, &json!({"member": "pinion"})).unwrap();
        strip(&mut hp);
        let loft = hp.0.iter().find(|(c, _)| c == "solid.loft").map(|(_, a)| a).unwrap();
        let sections = loft["sections"].as_array().unwrap();
        assert_eq!(sections.len(), 15);
        assert_eq!(p["pinion_sections"], json!(15));
        // Every section is a closed outline of the same number of points, 11 teeth of 48.
        let outlines = sketch_lines(&hp.0);
        assert_eq!(outlines.len(), 15 + 2, "the sections and the two cone trims");
        assert!(outlines[..15].iter().all(|o| o.len() == 11 * 48));
        // Left-hand pinion (the default), so a right-hand gear.
        assert_eq!((g["gear_hand"].clone(), p["pinion_hand"].clone()), (json!("RH"), json!("LH")));
        assert_eq!(g["pinion"], p["pinion"]);
        assert_eq!((g["member"].clone(), p["member"].clone()), (json!("gear"), json!("pinion")));
        assert!(p["pinion"]["spiral_angle_deg"].as_f64().unwrap() > p["gear"]["spiral_angle_deg"].as_f64().unwrap());
        assert!(g.get("warnings").is_none() && p.get("warnings").is_none());

        let mut h = Fake::default();
        assert!(build(&mut h, Kind::Hypoid, &json!({"member": "both"})).is_err(), "pair, gear or pinion");
        assert!(build(&mut h, Kind::Hypoid, &json!({"offset": 50})).is_err());
        assert!(h.0.is_empty());
    }

    #[test]
    fn internal_is_a_ring_sketch_extruded() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Internal, &json!({"teeth": 60, "pinion_teeth": 50})).unwrap();
        strip(&mut h);
        assert_eq!(names(&h), ["sketch.create", "sketch.line", "sketch.circle.center", "sketch.finish", "solid.extrude"]);
        assert_eq!(h.0[2].1["diameter"], json!(2.0 * (62.5 + 6.0)));
        assert_eq!(out["inner_diameter_mm"], json!(116.0));
        assert_eq!(out["warnings"].as_array().unwrap().len(), 1, "50 in 60 is too close");
        let mut h = Fake::default();
        assert!(build(&mut h, Kind::Internal, &json!({"teeth": 6})).is_err());
        assert!(h.0.is_empty());
    }

    #[test]
    fn planetary_builds_sun_planets_and_ring_as_separate_bodies() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Planetary, &json!({"sun_teeth": 12, "planet_teeth": 18, "planets": 3, "planet_bore": 5})).unwrap();
        strip(&mut h);
        let extrudes: Vec<&Value> = h.0.iter().filter(|(c, _)| c == "solid.extrude").map(|(_, a)| a).collect();
        assert_eq!(extrudes.len(), 5);
        assert!(extrudes.iter().all(|e| e["operation"] == json!("new")));
        assert_eq!(out["ring_teeth"], json!(48));
        assert_eq!(out["ratio_ring_fixed"], json!(5.0));
        // Each planet's bore sits at its centre.
        let bores: Vec<&Value> = h.0.iter().filter(|(c, _)| c == "sketch.circle.center").map(|(_, a)| a).collect();
        assert_eq!(bores.len(), 4, "three planet bores and the ring's outer circle");
        assert_eq!(bores[0]["center"], json!([0.0, 0.0]), "built about its own origin, then placed");
        assert_eq!(out["planet_centres_mm"][0], json!([30.0, 0.0]));

        let mut h = Fake::default();
        assert!(build(&mut h, Kind::Planetary, &json!({"planets": 7})).is_err());
        assert!(h.0.is_empty());
    }

    #[test]
    fn cycloidal_builds_a_placed_pair() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Cycloidal, &json!({"teeth": 60, "mate_teeth": 10, "module": 1, "mate_bore": 2})).unwrap();
        strip(&mut h);
        assert_eq!(out["bodies"].as_array().unwrap().len(), 2);
        assert_eq!(out["centre_distance_mm"], json!(35.0));
        let mate_bore = h.0.iter().find(|(c, _)| c == "sketch.circle.center").map(|(_, a)| a).unwrap();
        assert_eq!(mate_bore["center"], json!([0.0, 0.0]), "built about its own origin, then placed");
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Cycloidal, &json!({"build": "gear"})).unwrap();
        strip(&mut h);
        assert_eq!(out["bodies"].as_array().unwrap().len(), 1);
        // Equal gears get distinct body names.
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Cycloidal, &json!({"teeth": 20, "mate_teeth": 20})).unwrap();
        strip(&mut h);
        assert_ne!(out["bodies"][0], out["bodies"][1]);
    }

    #[test]
    fn cycloidal_drive_builds_disc_with_holes_and_housing() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::CycloidalDrive, &json!({"disc_bore": 10, "output_holes": 6, "output_pin_diameter": 4, "output_circle_diameter": 34})).unwrap();
        strip(&mut h);
        assert_eq!(out["ratio"], json!(11.0));
        let holes: Vec<&Value> = h.0.iter().filter(|(c, a)| c == "sketch.circle.center" && a["diameter"] == json!(7.0)).map(|(_, a)| a).collect();
        assert_eq!(holes.len(), 6);
        assert_eq!(holes[0]["center"], json!([17.0, 0.0]), "about the disc's own centre, which is then placed at (e, 0)");
        let extrudes = h.0.iter().filter(|(c, _)| c == "solid.extrude").count();
        assert_eq!(extrudes, 2);
        // Holes that cannot fit are refused before anything is built.
        let mut h = Fake::default();
        assert!(build(&mut h, Kind::CycloidalDrive, &json!({"output_holes": 20, "output_circle_diameter": 34})).is_err());
        assert!(build(&mut h, Kind::CycloidalDrive, &json!({"eccentricity": 10})).is_err());
        assert!(h.0.is_empty());
    }

    #[test]
    fn crowned_spur_is_a_loft_of_thinner_end_sections() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Spur, &json!({"teeth": 20, "thickness": 12, "crowning": 0.05, "root_fillet": 0.38})).unwrap();
        strip(&mut h);
        let loft = h.0.iter().find(|(c, _)| c == "solid.loft").map(|(_, a)| a).unwrap();
        assert_eq!(loft["sections"].as_array().unwrap().len(), 7);
        assert!(h.0.iter().all(|(c, _)| c != "solid.extrude"));
        // Sections sit at even heights through the face width.
        let offsets: Vec<f64> = h.0.iter().filter(|(c, _)| c == "sketch.create").map(|(_, a)| a["offset"].as_f64().unwrap_or(0.0)).collect();
        assert_eq!(offsets, [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0]);
        // The end sections' teeth are thinner than the middle's: compare a tooth flank point.
        let lines: Vec<&Value> = h.0.iter().filter(|(c, _)| c == "sketch.line").map(|(_, a)| a).collect();
        let angle = |v: &Value, i: usize| v["points"][i][1].as_f64().unwrap().atan2(v["points"][i][0].as_f64().unwrap());
        let i = 10;
        // Tooth 0's first flank lies at negative angles; a thinner tooth brings it closer to 0.
        assert!(angle(lines[0], i) < 0.0);
        assert!(angle(lines[0], i) > angle(lines[3], i) + 1e-4, "end tooth is thinner than the middle");
        assert!((angle(lines[0], i) - angle(lines[6], i)).abs() < 1e-9, "both ends match");
        assert_eq!(out["crowning_mm"], json!(0.05));
        assert_eq!(out["root_fillet_mm"], json!(0.76));
        // Too much crowning is refused, by name, before anything is built.
        let mut h = Fake::default();
        assert!(matches!(build(&mut h, Kind::Spur, &json!({"crowning": 1.0})), Err(Failure::Input("crowning", _))));
        assert!(h.0.is_empty());
    }

    #[test]
    fn shift_and_undercut_advice_reach_the_reply() {
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Spur, &json!({"teeth": 10})).unwrap();
        strip(&mut h);
        let w = out["warnings"][0].as_str().unwrap();
        assert!(w.contains("profile shift of 0.415"), "{w}");
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Spur, &json!({"teeth": 10, "profile_shift": 0.45})).unwrap();
        strip(&mut h);
        assert!(out["warnings"].as_array().unwrap().is_empty());
        assert!(out["centre_distance_note"].as_str().unwrap().contains("x2 = -x1"));
        assert_eq!(out["tip_diameter_mm"], json!(2.0 * (10.0 + 2.0 * 1.45)));
        // Helical takes the shift in the normal plane.
        let mut h = Fake::default();
        assert!(build(&mut h, Kind::Helical, &json!({"profile_shift": 0.3, "tip_relief": 0.04})).is_ok());
        // A planetary set refuses a shift but takes a fillet.
        let mut h = Fake::default();
        assert!(build(&mut h, Kind::Planetary, &json!({"root_fillet": 0.38})).is_ok());
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Planetary, &json!({"profile_shift": 0.3, "root_fillet": 0.38})).unwrap();
        strip(&mut h);
        assert_eq!(out["ring_teeth"], json!(48), "shift is ignored for planetary sets");
        // The rack's pinion moves out with its shift.
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Rack, &json!({"pinion_teeth": 10, "profile_shift": 0.5})).unwrap();
        strip(&mut h);
        assert!((out["pinion"]["centre_in_sketch_mm"][1].as_f64().unwrap() - 11.0).abs() < 1e-9);
    }

    const ALL: [(&str, Kind); 13] = [
        ("spur", Kind::Spur),
        ("spur crowned", Kind::Spur),
        ("helical", Kind::Helical),
        ("herringbone", Kind::Herringbone),
        ("bevel", Kind::Bevel),
        ("hypoid", Kind::Hypoid),
        ("worm", Kind::Worm),
        ("worm-wheel", Kind::WormWheel),
        ("rack", Kind::Rack),
        ("internal", Kind::Internal),
        ("planetary", Kind::Planetary),
        ("cycloidal", Kind::Cycloidal),
        ("cycloidal-drive", Kind::CycloidalDrive),
    ];

    fn params_for(label: &str, pitch: bool) -> Value {
        let mut p = match label {
            "spur crowned" => json!({"crowning": 0.05, "bore": 6}),
            "worm" => json!({"length": 60}),
            "rack" => json!({"pinion_bore": 6}),
            "planetary" => json!({"planet_bore": 4, "sun_bore": 4}),
            "cycloidal-drive" => json!({"disc_bore": 10, "output_holes": 6, "output_pin_diameter": 4, "output_circle_diameter": 34}),
            _ => json!({}),
        };
        p["pitch_geometry"] = json!(pitch);
        p
    }

    /// The parts an entry made: for each component, the commands sent while it was active.
    fn parts(h: &Fake) -> Vec<Vec<(String, Value)>> {
        let mut parts = Vec::new();
        let mut open: Option<Vec<(String, Value)>> = None;
        for (c, a) in &h.0 {
            match c.as_str() {
                "component.create" => {
                    assert!(open.is_none(), "a component was started inside another");
                    open = Some(Vec::new());
                }
                "component.activate" => parts.push(open.take().expect("activate without a part")),
                "occurrence.move" => assert!(open.is_none(), "a part is moved only after its component is closed"),
                "document.inspect" => assert!(open.is_none() && parts.is_empty(), "names are read before anything is built"),
                _ => open.as_mut().unwrap_or_else(|| panic!("{c} sent outside any part's component")).push((c.clone(), a.clone())),
            }
        }
        assert!(open.is_none(), "a part was left open");
        parts
    }

    #[test]
    fn every_gear_is_its_own_movable_component() {
        for (label, kind) in ALL {
            let mut h = Fake::default();
            build(&mut h, kind, &params_for(label, false)).unwrap();
            let parts = parts(&h);
            let expected = match kind {
                Kind::Rack | Kind::Cycloidal | Kind::CycloidalDrive | Kind::Bevel | Kind::Hypoid => 2,
                Kind::Planetary => 5,
                _ => 1,
            };
            assert_eq!(parts.len(), expected, "{label}");
            for (c, a) in &h.0 {
                if c == "component.create" {
                    // Inside the active component, never grounded, named like the part.
                    assert_eq!(a["grounded"], json!(false), "{label}");
                    assert!(a.get("parent").is_none(), "{label}: made in the active component");
                    assert!(a["name"].as_str().is_some_and(|n| !n.is_empty()), "{label}");
                }
                if c == "component.activate" {
                    // Back to the component that was active, by the id component.create gave.
                    assert_eq!(a["component"], json!(7), "{label}");
                }
            }
            // Each part has a solid of its own.
            for part in &parts {
                assert!(part.iter().any(|(c, _)| c.starts_with("solid.")), "{label}: a part without a solid");
            }
        }
    }

    fn sketch_lines(part: &[(String, Value)]) -> Vec<Vec<[f64; 2]>> {
        part.iter()
            .filter(|(c, a)| c == "sketch.line" && a["closed"] == json!(true))
            .map(|(_, a)| a["points"].as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect())
            .collect()
    }

    /// Applies a placement matrix (row-major 3 × 4) to a point of a sketch on `plane`, and reads
    /// the result back in that plane's sketch coordinates.
    fn placed(plane: &str, m: &[f64], p: [f64; 2]) -> [f64; 2] {
        let [u, v, _] = plane_axes(plane);
        let local = [p[0] * u[0] + p[1] * v[0], p[0] * u[1] + p[1] * v[1], p[0] * u[2] + p[1] * v[2]];
        let w: Vec<f64> = (0..3).map(|i| m[4 * i] * local[0] + m[4 * i + 1] * local[1] + m[4 * i + 2] * local[2] + m[4 * i + 3]).collect();
        [w[0] * u[0] + w[1] * u[1] + w[2] * u[2], w[0] * v[0] + w[1] * v[1] + w[2] * v[2]]
    }

    fn close(a: &[[f64; 2]], b: &[[f64; 2]]) {
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(b) {
            assert!((p[0] - q[0]).abs() < 1e-5 && (p[1] - q[1]).abs() < 1e-5, "{p:?} vs {q:?}");
        }
    }

    #[test]
    fn placed_parts_land_exactly_where_the_mesh_checks_put_them() {
        for plane in ["XY", "XZ", "YZ"] {
            // Planetary: each planet's outline, moved by its matrix, is the layout's planet.
            let mut h = Fake::default();
            build(&mut h, Kind::Planetary, &json!({"plane": plane})).unwrap();
            let moves: Vec<Vec<f64>> = h.0.iter().filter(|(c, _)| c == "occurrence.move").map(|(_, a)| a["matrix"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).collect();
            assert_eq!(moves.len(), 3, "{plane}: sun and ring stay put, three planets move");
            let p = Planetary { sun_teeth: 12, planet_teeth: 18, planets: 3, module: 2.0, pressure_angle: 20.0, backlash: 0.0, flank_points: 8, rim: 6.0, mods: Mods::default() };
            let (_, planets, _) = p.layout().unwrap();
            let all = parts(&h);
            for (i, (want, _)) in planets.iter().enumerate() {
                let local = &sketch_lines(&all[i + 1])[0];
                let got: Vec<[f64; 2]> = local.iter().map(|q| placed(plane, &moves[i], *q)).collect();
                close(&got, want);
            }
            // Each move goes to the planet's own occurrence.
            let occ: Vec<&Value> = h.0.iter().filter(|(c, _)| c == "occurrence.move").map(|(_, a)| &a["occurrence"]).collect();
            assert_eq!(occ, [&json!(202), &json!(203), &json!(204)]);

            // Rack: the pinion lands where pinion_in_mesh puts it.
            let mut h = Fake::default();
            build(&mut h, Kind::Rack, &json!({"plane": plane, "profile_shift": 0.3})).unwrap();
            let m: Vec<f64> = h.0.iter().find(|(c, _)| c == "occurrence.move").map(|(_, a)| a["matrix"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).unwrap();
            let r = Rack { teeth: 20, module: 2.0, pressure_angle: 20.0, backlash: 0.0, back: 5.0 };
            let g = r.pinion_with(16, 8, Mods { shift: 0.3, ..Mods::default() });
            let (want, _) = r.pinion_in_mesh(&g, 10).unwrap();
            let local = &sketch_lines(&parts(&h)[1])[0];
            close(&local.iter().map(|q| placed(plane, &m, *q)).collect::<Vec<_>>(), &want);

            // Cycloidal: the mate lands where pair() puts it.
            let mut h = Fake::default();
            build(&mut h, Kind::Cycloidal, &json!({"plane": plane})).unwrap();
            let m: Vec<f64> = h.0.iter().find(|(c, _)| c == "occurrence.move").map(|(_, a)| a["matrix"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).unwrap();
            let cg = CycloidalGear { teeth: 60, mate_teeth: 10, module: 1.0, backlash: 0.0, flank_points: 12 };
            let (_, (want, _)) = cg.pair().unwrap();
            let local = &sketch_lines(&parts(&h)[1])[0];
            close(&local.iter().map(|q| placed(plane, &m, *q)).collect::<Vec<_>>(), &want);

            // Cycloidal drive: the disc is only moved, by the eccentricity along x.
            let mut h = Fake::default();
            build(&mut h, Kind::CycloidalDrive, &json!({"plane": plane})).unwrap();
            let m: Vec<f64> = h.0.iter().find(|(c, _)| c == "occurrence.move").map(|(_, a)| a["matrix"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).unwrap();
            assert_eq!(placed(plane, &m, [0.0, 0.0]), [1.5, 0.0]);
            assert_eq!(placed(plane, &m, [1.0, 2.0]), [2.5, 2.0]);
        }
    }

    #[test]
    fn every_sent_matrix_passes_solidcrafts_rigidity_check() {
        for (label, kind) in ALL {
            for plane in ["XY", "XZ", "YZ"] {
                let mut p = params_for(label, false);
                p["plane"] = json!(plane);
                let mut h = Fake::default();
                build(&mut h, kind, &p).unwrap();
                for (_, a) in h.0.iter().filter(|(c, _)| c == "occurrence.move") {
                    let m: Vec<f64> = a["matrix"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                    // As sent, through JSON: |RᵀR − I| below SolidCraft's 1e-9.
                    let mut worst: f64 = 0.0;
                    for i in 0..3 {
                        for j in 0..3 {
                            let dot: f64 = (0..3).map(|k| m[4 * k + i] * m[4 * k + j]).sum();
                            worst = worst.max((dot - if i == j { 1.0 } else { 0.0 }).abs());
                        }
                    }
                    assert!(worst < 1e-12, "{label} {plane}: {worst}");
                }
            }
        }
    }

    #[test]
    fn placement_matrices_are_rigid() {
        for plane in ["XY", "XZ", "YZ"] {
            for turn in [0.0, 0.3, -2.0, PI] {
                let m = placement_matrix(plane, Placement { centre: [3.0, -4.0], turn });
                // Rows of the 3 × 3 part are orthonormal, and the determinant is +1.
                let r = |i: usize, j: usize| m[4 * i + j];
                for i in 0..3 {
                    for j in 0..3 {
                        let dot: f64 = (0..3).map(|k| r(i, k) * r(j, k)).sum();
                        // SolidCraft's occurrence.move refuses |RᵀR − I| above 1e-9.
                        assert!((dot - if i == j { 1.0 } else { 0.0 }).abs() < 1e-12, "{plane} {turn}: {dot}");
                    }
                }
                let det = r(0, 0) * (r(1, 1) * r(2, 2) - r(1, 2) * r(2, 1)) - r(0, 1) * (r(1, 0) * r(2, 2) - r(1, 2) * r(2, 0))
                    + r(0, 2) * (r(1, 0) * r(2, 1) - r(1, 1) * r(2, 0));
                assert!((det - 1.0).abs() < 1e-12);
                // The plane's normal is the axis: it stays put.
                let n = plane_axes(plane)[2];
                for i in 0..3 {
                    let v: f64 = (0..3).map(|k| r(i, k) * n[k]).sum();
                    assert!((v - n[i]).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn pitch_geometry_is_off_unless_asked_for() {
        for (label, kind) in ALL {
            let mut h = Fake::default();
            build(&mut h, kind, &params_for(label, false)).unwrap();
            // The only construction geometry: a cone gear's trim axis and a cutter's axis.
            assert!(h.0.iter().all(|(_, a)| a.get("construction").is_none() || a["ids"] == json!(["axis"]) || a["ids"] == json!(["cutter"])), "{label}");
            assert!(h.0.iter().all(|(_, a)| !a["name"].as_str().is_some_and(|n| n.contains(" pitch "))), "{label}");
        }
    }

    #[test]
    fn pitch_geometry_is_a_construction_sketch_after_each_body() {
        for (label, kind) in ALL {
            let mut h = Fake::default();
            let out = build(&mut h, kind, &params_for(label, true)).unwrap();
            let parts = parts(&h);
            let mut with_pitch = 0;
            for part in &parts {
                let Some(at) = part.iter().position(|(c, a)| c == "sketch.create" && a["name"].as_str().is_some_and(|n| n.ends_with(" pitch circle") || n.ends_with(" pitch line"))) else {
                    continue;
                };
                with_pitch += 1;
                // After every solid of the part, and holding exactly one construction curve.
                let last_solid = part.iter().rposition(|(c, _)| c.starts_with("solid.")).unwrap();
                assert!(at > last_solid, "{label}: pitch sketch before the body");
                assert_eq!(part.len(), at + 3, "{label}: create, one curve, finish");
                let (curve, args) = &part[at + 1];
                assert_eq!(args["construction"], json!(true), "{label}");
                assert_eq!(part[at + 2].0, "sketch.finish");
                let name = part[at].1["name"].as_str().unwrap();
                if curve == "sketch.circle.center" {
                    assert!(name.ends_with(" pitch circle"));
                    assert_eq!(args["center"], json!([0.0, 0.0]), "{label}: about the part's own origin");
                } else {
                    assert_eq!(curve, "sketch.line");
                    assert!(name.ends_with(" pitch line"));
                }
            }
            let expected = match kind {
                Kind::Worm | Kind::CycloidalDrive => 0,
                Kind::Rack | Kind::Cycloidal | Kind::Bevel | Kind::Hypoid => 2,
                Kind::Planetary => 5,
                _ => 1,
            };
            assert_eq!(with_pitch, expected, "{label}: {out}");
        }
    }

    #[test]
    fn pitch_geometry_has_the_pitch_sizes() {
        let radius_of = |kind: Kind, p: Value| -> Vec<f64> {
            let mut h = Fake::default();
            build(&mut h, kind, &p).unwrap();
            h.0.iter().filter(|(c, a)| c == "sketch.circle.center" && a["construction"] == json!(true)).map(|(_, a)| a["radius"].as_f64().unwrap()).collect()
        };
        // Spur: m z / 2 = 20, on the top face.
        assert_eq!(radius_of(Kind::Spur, json!({"pitch_geometry": true})), [20.0]);
        // Helical: the transverse pitch radius.
        let r = radius_of(Kind::Helical, json!({"pitch_geometry": true, "helix_angle": 30}))[0];
        assert!((r - 20.0 / 30f64.to_radians().cos()).abs() < 1e-5);
        // Planetary 12/18/48, m2: sun 12, planets 18, ring 48.
        assert_eq!(radius_of(Kind::Planetary, json!({"pitch_geometry": true})), [12.0, 18.0, 18.0, 18.0, 48.0]);
        // Bevel 20:40: each gear's heel pitch circle (m z / 2), where the heel's pitch circle is:
        // 1.25 m · sin δ above the back face, which sits at the heel's root circle.
        assert_eq!(radius_of(Kind::Bevel, json!({"pitch_geometry": true, "teeth": 20, "mate_teeth": 40})), [20.0, 40.0]);
        let mut h = Fake::default();
        build(&mut h, Kind::Bevel, &json!({"pitch_geometry": true, "teeth": 20, "mate_teeth": 40})).unwrap();
        let offsets: Vec<f64> = h.0.iter().filter(|(_, a)| a["name"].as_str().is_some_and(|n| n.ends_with(" pitch circle"))).map(|(_, a)| a["offset"].as_f64().unwrap()).collect();
        let d = 0.5f64.atan();
        assert!((offsets[0] - 2.5 * d.sin()).abs() < 1e-6 && (offsets[1] - 2.5 * d.cos()).abs() < 1e-6, "{offsets:?}");
        let mut h = Fake::default();
        build(&mut h, Kind::Spur, &json!({"pitch_geometry": true, "thickness": 12})).unwrap();
        let sk = h.0.iter().find(|(_, a)| a["name"].as_str().is_some_and(|n| n.ends_with(" pitch circle"))).unwrap();
        assert_eq!(sk.1["offset"], json!(12.0), "spur: on the top face");
        // Rack: the pitch line runs the whole rack on y = 0; the pinion's circle is m z / 2 = 16.
        let mut h = Fake::default();
        build(&mut h, Kind::Rack, &json!({"pitch_geometry": true, "teeth": 10})).unwrap();
        let line = h.0.iter().find(|(c, a)| c == "sketch.line" && a["construction"] == json!(true)).unwrap();
        assert_eq!(line.1["points"], json!([[0.0, 0.0], [round(10.0 * 2.0 * PI), 0.0]]));
        assert_eq!(radius_of(Kind::Rack, json!({"pitch_geometry": true})), [16.0]);
        // Not a boolean: refused before anything is built.
        let mut h = Fake::default();
        assert!(matches!(build(&mut h, Kind::Spur, &json!({"pitch_geometry": "yes"})), Err(Failure::Input("pitch_geometry", _))));
        assert!(h.0.is_empty());
    }

    #[test]
    fn every_command_sent_is_allowed_by_the_manifest() {
        let m: Value = serde_json::from_str(include_str!("../package/plugin.json")).unwrap();
        let allowed: Vec<&str> = m["runtime"]["commands"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
        for (label, kind) in ALL {
            let mut h = Fake::default();
            build(&mut h, kind, &params_for(label, true)).unwrap();
            for (c, _) in &h.0 {
                assert!(allowed.contains(&c.as_str()), "{label}: {c} is not in the manifest's commands");
            }
        }
        // One Gear entry; its Type lists every kind the code builds.
        let entries = m["runtime"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["name"], json!("gear"));
    }

    /// A design that already holds things: `document.inspect` reports `doc`.
    struct Busy(Fake, Value);
    impl Host for Busy {
        fn run(&mut self, command: &str, args: Value) -> Result<Value, Failure> {
            let reply = self.0.run(command, args)?;
            Ok(if command == "document.inspect" { self.1.clone() } else { reply })
        }
        fn progress(&mut self, _: f32, _: &str) {}
        fn cancelled(&mut self) -> bool {
            false
        }
    }

    /// Every name the run gave anything: components, sketches and bodies.
    fn given_names(h: &Fake) -> Vec<String> {
        h.0.iter()
            .flat_map(|(c, a)| match c.as_str() {
                "component.create" | "sketch.create" => a["name"].as_str().map(str::to_owned),
                c if c.starts_with("solid.") => a["body_name"].as_str().map(str::to_owned),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_second_gear_of_the_same_kind_gets_free_names() {
        // The design already has the gear from an earlier run (as the live preview sees it).
        let doc = json!({
            "timeline": [{"id": 1, "name": "Spur gear z20 m2", "type": "sketch"}, {"id": 2, "name": "Extrude1", "type": "extrude"}],
            "sketches": [{"id": 1, "name": "Spur gear z20 m2"}],
            "bodies": ["Spur gear z20 m2"],
        });
        let mut h = Busy(Fake::default(), doc);
        let out = build(&mut h, Kind::Spur, &json!({"pitch_geometry": true})).unwrap();
        let names = given_names(&h.0);
        assert!(!names.is_empty());
        for n in &names {
            assert!(n.starts_with("Spur gear z20 m2 (2)"), "{n}");
        }
        assert_eq!(out["body"], json!("Spur gear z20 m2 (2)"));
        assert_eq!(out["component"], json!("Spur gear z20 m2 (2)"));
        // Names are read once, read-only, before anything is built.
        let reads: Vec<usize> = h.0 .0.iter().enumerate().filter(|(_, (c, _))| c == "document.inspect").map(|(i, _)| i).collect();
        assert_eq!(reads, [0]);
        assert_eq!(h.0 .0[0].1, json!({"measure": false, "timeline": "summary", "bodies": "names"}));
    }

    #[test]
    fn free_suffix_ignores_case_counts_a_parts_own_sketches_and_skips_lookalikes() {
        let taken = |names: &[&str]| names.iter().map(|n| n.to_lowercase()).collect::<Vec<_>>();
        // Nothing there: the plain name.
        assert_eq!(free_suffix(&taken(&[]), &["Spur gear z20 m2"]), "");
        // A different gear whose name merely starts the same does not count.
        assert_eq!(free_suffix(&taken(&["Spur gear z20 m25", "Spur gear z20 m2x"]), &["Spur gear z20 m2"]), "");
        // Any case; and a part's own sketch (`<name> pitch circle`) marks the name as used.
        assert_eq!(free_suffix(&taken(&["SPUR GEAR Z20 M2"]), &["Spur gear z20 m2"]), " (2)");
        assert_eq!(free_suffix(&taken(&["Spur gear z20 m2 pitch circle"]), &["Spur gear z20 m2"]), " (2)");
        // (2) and (3) taken too: (4).
        assert_eq!(free_suffix(&taken(&["Spur gear z20 m2", "Spur gear z20 m2 (2)", "spur gear z20 m2 (3) axis"]), &["Spur gear z20 m2"]), " (4)");
        // Several names share one suffix: one taken moves them all.
        assert_eq!(free_suffix(&taken(&["Planet 2 z12/18/48 m2"]), &["Sun z12/18/48 m2", "Planet 2 z12/18/48 m2"]), " (2)");
    }

    #[test]
    fn every_part_of_a_set_moves_to_the_same_free_suffix() {
        let doc = json!({"sketches": [{"name": "Planet 2 z12/18/48 m2"}], "timeline": [], "bodies": []});
        let mut h = Busy(Fake::default(), doc);
        let out = build(&mut h, Kind::Planetary, &json!({})).unwrap();
        let comps = out["components"].as_array().unwrap();
        assert_eq!(comps.len(), 5);
        assert!(comps.iter().all(|c| c.as_str().unwrap().ends_with(" (2)")), "{comps:?}");
        // Body names alone (from bodies: "names") count too.
        let mut h = Busy(Fake::default(), json!({"bodies": ["Rack m2 x20"]}));
        let out = build(&mut h, Kind::Rack, &json!({})).unwrap();
        assert_eq!((out["body"].clone(), out["pinion"]["body"].clone()), (json!("Rack m2 x20 (2)"), json!("Pinion z16 m2 (2)")));
    }

    fn gear_schema() -> Value {
        let m: Value = serde_json::from_str(include_str!("../package/plugin.json")).unwrap();
        m["runtime"]["entries"][0]["input_schema"].clone()
    }

    fn types() -> Vec<String> {
        gear_schema()["properties"]["type"]["oneOf"].as_array().unwrap().iter().map(|o| o["const"].as_str().unwrap().to_owned()).collect()
    }

    /// The manifest's conditions only ever test `type`, with `eq` or `in`.
    fn holds(cond: &Value, ty: &str) -> bool {
        assert_eq!(cond["field"], json!("type"), "{cond}");
        match (cond.get("eq"), cond.get("in")) {
            (Some(v), None) => v == ty,
            (None, Some(list)) => list.as_array().unwrap().iter().any(|v| v == ty),
            _ => panic!("condition {cond}"),
        }
    }

    fn visible(prop: &Value, ty: &str) -> bool {
        prop.get("x-solidcraft-visible-when").is_none_or(|c| holds(c, ty))
    }

    #[test]
    fn the_type_dropdown_covers_every_kind_and_comes_first() {
        let schema = gear_schema();
        assert_eq!(schema["required"], json!(["type"]), "required fields come first in the dialog");
        // Declared first, for hosts that keep the declared order (serde_json's map sorts keys,
        // so read the manifest's text).
        let text = include_str!("../package/plugin.json");
        let props = text.find("\"properties\"").unwrap();
        let first_key = text[props + 13..].split('"').nth(1);
        assert_eq!(first_key, Some("type"));
        let types = types();
        assert_eq!(types.len(), 12);
        for t in &types {
            assert!(Kind::from_entry(t).is_some(), "{t} has no builder");
        }
        // Every condition names real types; every conditional default fits its field.
        for (key, prop) in schema["properties"].as_object().unwrap() {
            if let Some(c) = prop.get("x-solidcraft-visible-when") {
                let list: Vec<&Value> = match (c.get("eq"), c.get("in")) {
                    (Some(v), None) => vec![v],
                    (None, Some(l)) => l.as_array().unwrap().iter().collect(),
                    _ => panic!("{key}: {c}"),
                };
                assert!(!list.is_empty() && list.iter().all(|v| types.iter().any(|t| *v == t)), "{key}: {c}");
            }
            for rule in prop.get("x-solidcraft-defaults").and_then(Value::as_array).into_iter().flatten() {
                for t in &types {
                    let _ = holds(&rule["when"], t);
                }
                let v = &rule["value"];
                if let Some(x) = v.as_f64() {
                    assert!(prop.get("minimum").is_none_or(|m| x >= m.as_f64().unwrap()), "{key}: {rule}");
                    assert!(prop.get("maximum").is_none_or(|m| x <= m.as_f64().unwrap()), "{key}: {rule}");
                } else {
                    let ok = prop["oneOf"].as_array().is_some_and(|o| o.iter().any(|o| o["const"] == *v));
                    assert!(ok, "{key}: {rule}");
                }
            }
        }
    }

    /// Parsed for every type (by `common`), used only where the dialog shows them.
    const COMMON: [&str; 4] = ["bore", "backlash", "flank_points", "pitch_geometry"];

    fn bad_field(ty: &str, key: &str) -> Option<&'static str> {
        let mut params = json!({"type": ty});
        params[key] = json!("bogus");
        match run_entry(&mut Fake::default(), "gear", &params) {
            Ok(_) => None,
            Err(Failure::Input(field, _)) => Some(field),
            Err(e) => panic!("{ty} {key}: {e:?}"),
        }
    }

    #[test]
    fn every_field_the_dialog_shows_is_used_and_hidden_ones_change_nothing() {
        let schema = gear_schema();
        for ty in types() {
            // Every type builds from the dialog's defaults alone.
            let mut h = Fake::default();
            run_entry(&mut h, "gear", &json!({"type": ty})).unwrap_or_else(|e| panic!("{ty}: {e:?}"));
            for (key, prop) in schema["properties"].as_object().unwrap() {
                if key == "type" {
                    continue;
                }
                let refused = bad_field(&ty, key);
                if visible(prop, &ty) {
                    assert_eq!(refused, Some(key.as_str()), "{ty}: the dialog shows `{key}` but the plugin ignores it");
                } else if !COMMON.contains(&key.as_str()) {
                    assert_eq!(refused, None, "{ty}: the plugin reads `{key}`, which the dialog hides");
                }
            }
        }
    }

    #[test]
    fn the_gear_entry_builds_each_type_exactly_as_its_own_builder() {
        for ty in types() {
            let kind = Kind::from_entry(&ty).unwrap();
            let (mut a, mut b) = (Fake::default(), Fake::default());
            let out = run_entry(&mut a, "gear", &json!({"type": ty, "pitch_geometry": true})).unwrap();
            build(&mut b, kind, &json!({"pitch_geometry": true})).unwrap();
            assert_eq!(a.0, b.0, "{ty}");
            assert_eq!(out["type"], json!(ty));
        }
        // No type means spur; a wrong one is refused before anything is built.
        let mut h = Fake::default();
        assert_eq!(run_entry(&mut h, "gear", &json!({})).unwrap()["type"], json!("spur"));
        for bad in [json!({"type": "sprocket"}), json!({"type": 3})] {
            let mut h = Fake::default();
            assert!(matches!(run_entry(&mut h, "gear", &bad), Err(Failure::Input("type", _))), "{bad}");
            assert!(h.0.is_empty());
        }
        assert!(matches!(run_entry(&mut Fake::default(), "nope", &json!({})), Err(Failure::Input("entry", _))));
    }

    #[test]
    fn type_dependent_defaults_match_the_plugins_own() {
        // Each conditional default is what the plugin would use with the field left out, so the
        // dialog and a script that omits the field build the same gear.
        let schema = gear_schema();
        for (key, prop) in schema["properties"].as_object().unwrap() {
            if key == "type" {
                continue;
            }
            for ty in types() {
                if !visible(prop, &ty) {
                    continue;
                }
                let rules = prop.get("x-solidcraft-defaults").and_then(Value::as_array).cloned().unwrap_or_default();
                let shown = rules.iter().find(|r| holds(&r["when"], &ty)).map(|r| r["value"].clone()).or_else(|| prop.get("default").cloned());
                let Some(shown) = shown else { continue };
                let (mut a, mut b) = (Fake::default(), Fake::default());
                let mut with = json!({"type": ty});
                with[key] = shown.clone();
                run_entry(&mut a, "gear", &with).unwrap_or_else(|e| panic!("{ty} {key}={shown}: {e:?}"));
                run_entry(&mut b, "gear", &json!({"type": ty})).unwrap();
                assert_eq!(a.0, b.0, "{ty}: `{key}` defaults to {shown} in the dialog but not in the plugin");
            }
        }
    }

    #[test]
    fn the_gear_command_names_an_icon_the_package_ships_in_palette_roles() {
        let m: Value = serde_json::from_str(include_str!("../package/plugin.json")).unwrap();
        let icon = m["runtime"]["entries"][0]["input_schema"]["x-solidcraft-icon"].as_str().unwrap();
        assert_eq!(icon, "icons/gear.svg");
        // build.sh puts the generated icon at that path in the zip.
        assert!(include_str!("../build.sh").contains("\"icons/gear-command.svg\", \"gears-") && include_str!("../build.sh").contains("/icons/gear.svg\")"));
        let svg = include_str!("../icons/gear-command.svg");
        assert!(svg.contains("viewBox=\"0 0 64 64\"") && !svg.contains(" width=") && !svg.contains(" height="));
        // Only palette roles (ink, active-1, active-2), so it follows themes and accents.
        for colour in svg.split('"').filter(|v| v.starts_with('#')) {
            assert!(["#34465b", "#b9ddf8", "#328bd3"].contains(&colour), "{colour} is not a role chosen for the icon");
        }
        for part in svg.split("<path").skip(1) {
            let tag = part.split('>').next().unwrap();
            if tag.contains("stroke=") {
                assert!(tag.contains("stroke-width=\"2.55\"") && tag.contains("stroke-linejoin=\"round\"") && tag.contains("stroke-linecap=\"round\""));
            }
            let d = tag.split("d=\"").nth(1).unwrap().split('"').next().unwrap();
            assert!(d.chars().all(|c| "MLCQAZ0123456789 .-".contains(c)), "path data may use only absolute M L C Q A Z");
        }
        assert!(svg.len() < 64 * 1024);
    }

    #[test]
    fn every_type_option_has_a_picture_the_package_ships() {
        // The dropdown shows pictures only when every option names one that passes the check.
        let schema = gear_schema();
        let options = schema["properties"]["type"]["oneOf"].as_array().unwrap();
        assert_eq!(options.len(), 12);
        let build = include_str!("../build.sh");
        assert!(build.contains("z.write(f\"icons/{name}\""), "build.sh ships each option's picture");
        for o in options {
            let ty = o["const"].as_str().unwrap();
            assert_eq!(o["x-solidcraft-icon"], json!(format!("icons/types/{ty}.svg")), "{ty}");
            // build.sh copies icons/<type>.svg there: it must exist and follow the icon rules.
            let path = format!("{}/icons/{ty}.svg", env!("CARGO_MANIFEST_DIR"));
            let svg = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path} missing"));
            assert!(svg.contains("viewBox=\"0 0 64 64\"") && svg.len() < 64 * 1024, "{ty}");
            for colour in svg.split('"').filter(|v| v.starts_with('#')) {
                panic!("{ty}: fixed colour {colour}; the pictures use currentColor");
            }
            for part in svg.split("<path").skip(1) {
                let tag = part.split('>').next().unwrap();
                if tag.contains("stroke=\"currentColor\"") {
                    assert!(tag.contains("stroke-width=") && tag.contains("stroke-linejoin=\"round\"") && tag.contains("stroke-linecap=\"round\""), "{ty}");
                }
                let d = tag.split("d=\"").nth(1).unwrap().split('"').next().unwrap();
                assert!(d.chars().all(|c| "MLCQAZ0123456789 .-".contains(c)), "{ty}: path data");
            }
        }
    }

    #[test]
    fn a_bevel_mate_is_moved_exactly_to_its_pair_frame_on_every_plane() {
        let g = BevelGear { teeth: 20, mate_teeth: 40, module: 2.0, pressure_angle: 20.0, backlash: 0.0, flank_points: 8, face_width: 0.0 };
        let mate = BevelGear { teeth: 40, mate_teeth: 20, face_width: g.face(), ..g.clone() };
        let frame = bevel_pair_frame(&g, &mate, 0.0, 0.0, 0.0);
        for plane in ["XY", "XZ", "YZ"] {
            let mut h = Fake::default();
            let out = build(&mut h, Kind::Bevel, &json!({"teeth": 20, "mate_teeth": 40, "plane": plane})).unwrap();
            assert_eq!(out["components"].as_array().unwrap().len(), 2);
            let moves: Vec<&Value> = h.0.iter().filter(|(c, _)| c == "occurrence.move").map(|(_, a)| a).collect();
            assert_eq!(moves.len(), 1, "only the mate moves");
            assert_eq!(moves[0]["occurrence"], json!(202), "the mate's own placement");
            let m: Vec<f64> = moves[0]["matrix"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            // A point of the mate (sketch coords x, y, and z along the normal) lands where the
            // frame puts it, read in the same plane's coordinates.
            let [u, v, n] = plane_axes(plane);
            for p in [[0.0, 0.0, 0.0], [12.0, -3.0, 5.0], [-7.0, 9.0, -2.0]] {
                let local = [0, 1, 2].map(|i| p[0] * u[i] + p[1] * v[i] + p[2] * n[i]);
                let w = [0, 1, 2].map(|i| m[4 * i] * local[0] + m[4 * i + 1] * local[1] + m[4 * i + 2] * local[2] + m[4 * i + 3]);
                let got = [0, 1, 2].map(|k| [u, v, n][k].iter().zip(&w).map(|(a, b)| a * b).sum::<f64>());
                let want = frame.apply(p);
                for k in 0..3 {
                    assert!((got[k] - want[k]).abs() < 1e-5, "{plane} {p:?}: {got:?} vs {want:?}");
                }
            }
        }
        // Only the gear: one component, nothing moved.
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Bevel, &json!({"build": "gear"})).unwrap();
        assert!(out.get("components").is_none() && h.0.iter().all(|(c, _)| c != "occurrence.move"));
        // A hypoid pair: two components, the pinion moved where it was generated.
        let mut h = Fake::default();
        let out = build(&mut h, Kind::Hypoid, &json!({})).unwrap();
        assert_eq!(out["components"].as_array().unwrap().len(), 2);
        assert_eq!(h.0.iter().filter(|(c, _)| c == "occurrence.move").count(), 1);
        assert!(out.get("warnings").is_none());
    }
}

