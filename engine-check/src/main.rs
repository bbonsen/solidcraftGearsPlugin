//! Builds gear pairs with the packaged plugin inside SolidCraft's real engine (its Wasm runtime
//! driving a real session and kernel), then turns them through the mesh and measures, with the
//! kernel's exact interference check, whether the two bodies overlap anywhere.
use craft_plugin::{CommandSchema, Effect, FileGrant, HostError, PluginHost, Result};
use gears::gear::{bevel_pair_frame, Hypoid};
use gears::generate::offset_side;
use serde_json::{json, Value};
use solidcraft_engine::Session;
use std::f64::consts::PI;
use std::path::Path;
use std::time::Instant;

struct Engine {
    s: Session,
    occurrences: Vec<Value>,
}

const COMMANDS: [&str; 13] = ["sketch.create", "sketch.line", "sketch.circle.center", "sketch.finish", "solid.extrude", "solid.sweep", "solid.loft", "solid.revolve", "solid.pattern.circular", "component.create", "component.activate", "occurrence.move", "document.inspect"];

impl PluginHost for Engine {
    fn command_catalog(&self) -> Vec<CommandSchema> {
        COMMANDS.iter().map(|n| CommandSchema { name: n.to_string(), input_schema: json!({"type":"object"}), output_schema: json!({}), effect: Effect::Edit, group: None }).collect()
    }
    fn run_command(&mut self, name: &str, args: &Value) -> Result<Value> {
        let t = Instant::now();
        let out = self.s.execute(name, args).map_err(|e| HostError::CommandFailed { command: name.into(), reason: e.to_string() })?;
        if t.elapsed().as_millis() > 500 {
            eprintln!("   {name}: {} ms", t.elapsed().as_millis());
        }
        if name == "component.create" {
            self.occurrences.push(out["occurrence"].clone());
        }
        Ok(out)
    }
    fn begin_transaction(&mut self) -> Result<()> {
        Ok(())
    }
    fn commit_transaction(&mut self) -> Result<()> {
        Ok(())
    }
    fn rollback_transaction(&mut self) -> Result<()> {
        Ok(())
    }
    fn granted_folders(&self) -> Vec<FileGrant> {
        vec![]
    }
    fn log(&mut self, m: &str) {
        eprintln!("   log: {m}")
    }
    fn progress(&mut self, _: f32, _: &str) {}
}

fn clearance(s: &mut Session, a: &str, b: &str) -> (f64, f64) {
    let r = s.execute("inspect.clearance", &json!({"pairs": [[a, b]]})).expect("clearance");
    let overlap = r["overlaps"].as_array().and_then(|o| o.first()).map_or(0.0, |o| o["volume_mm3"].as_f64().unwrap_or(0.0));
    let near = r["near"].as_array().and_then(|o| o.first()).map_or(f64::NAN, |o| o["distance_mm"].as_f64().unwrap_or(f64::NAN));
    if r["unchecked_count"].as_u64().unwrap_or(0) > 0 {
        println!("   unchecked: {}", r["unchecked"]);
    }
    (overlap, near)
}

fn turn(s: &mut Session, occurrence: &Value, axis: [f64; 3], origin: [f64; 3], angle: f64) {
    s.execute("occurrence.move", &json!({"occurrence": occurrence, "space": "world", "axis": axis, "origin": origin, "angle": angle})).expect("move");
}

fn main() {
    // SolidCraft 0.6x registers its command families at start-up; the gears need none of CAM.
    // Without this feature (--no-default-features) the tool builds against SolidCraft 0.55.0.
    #[cfg(feature = "register-commands")]
    solidcraft_engine::cmd::install(&[("cam", &[])]);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../package");
    let manifest = craft_plugin::parse_manifest(&std::fs::read(dir.join("plugin.json")).unwrap(), "gears").expect("manifest");
    let wasm = std::fs::read(dir.join("gears.wasm")).unwrap();
    let only: Option<String> = std::env::args().nth(1);
    let cases = [
        ("default 30deg E8, LH pinion", json!({}), 30.0, 8.0, false),
        ("RH pinion 35deg E12", json!({"hand": "right", "spiral_angle": 35, "offset": 12}), 35.0, 12.0, true),
        ("Zerol 0deg E0", json!({"spiral_angle": 0, "offset": 0}), 0.0, 0.0, false),
    ];
    for (label, params, spiral, offset, pinion_right) in cases {
        if only.as_deref().is_some_and(|o| !label.starts_with(o)) {
            continue;
        }
        println!("== {label}");
        let mut p = params.clone();
        p["type"] = json!("hypoid");
        p["backlash"] = json!(0.1);
        let t = Instant::now();
        let (mut host, result) = craft_plugin_wasm::run(Engine { s: Session::default(), occurrences: vec![] }, &manifest, &wasm, "gear", &p);
        let out = match result {
            Ok(v) => v,
            Err(e) => {
                println!("   plugin failed: {e:?}");
                continue;
            }
        };
        println!("   built in {:.1} s", t.elapsed().as_secs_f64());
        let names: Vec<String> = out["components"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        let bodies = host.s.execute("document.inspect", &json!({})).unwrap();
        println!("   bodies: {}", bodies["bodies"]);
        let (gear_occ, pinion_occ) = (host.occurrences[0].clone(), host.occurrences[1].clone());
        // The same frame the plugin placed the pinion with.
        let h = Hypoid { gear_teeth: 37, pinion_teeth: 11, module: 2.0, pressure_angle: 20.0, spiral_angle: spiral, offset, backlash: 0.1, flank_points: 8, face_width: 0.0 };
        let (g, pn) = h.members().unwrap();
        let fr = bevel_pair_frame(&g.bevel, &pn.bevel, offset * offset_side(!pinion_right), 0.0, 0.0);
        let s = &mut host.s;
        let (a, b) = (names[0].as_str(), names[1].as_str());
        let ratio = 11.0 / 37.0;
        let step = 2.0 * PI / 11.0 / 5.0;
        let mut worst: f64 = 0.0;
        for i in 0..6 {
            let t = Instant::now();
            let (v, d) = clearance(s, a, b);
            worst = worst.max(v);
            println!("   position {i}: overlap {v:.4} mm3, nearest {d:.4} mm ({} ms)", t.elapsed().as_millis());
            // Turn the mesh on by a fifth of a pinion tooth: the pinion about its axis, the gear
            // the other way by the ratio.
            turn(s, &pinion_occ, fr.z, fr.origin, step);
            turn(s, &gear_occ, [0.0, 0.0, 1.0], [0.0, 0.0, 0.0], -step * ratio);
        }
        // The teeth touch: the pinion turned on its own by more than the play overlaps the gear.
        for extra in [0.01, -0.01, 0.03, -0.03] {
            turn(s, &pinion_occ, fr.z, fr.origin, extra);
            let (v, d) = clearance(s, a, b);
            println!("   pinion turned {extra:+} rad more ({:+.3} mm at mid-face): overlap {v:.4} mm3, nearest {d:.4} mm", extra * pn.bevel.mid_pitch_point().0);
            turn(s, &pinion_occ, fr.z, fr.origin, -extra);
        }
        println!("   worst overlap in mesh: {worst:.4} mm3");
    }
}
