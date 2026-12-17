//! Builds one model of each gear type with the packaged plugin in SolidCraft's real engine and
//! writes each body as an STL, for the README banner (tools/make_banner.py renders them).
//! Run: cargo run --release --bin banner_meshes -- <out dir>
use craft_plugin::{CommandSchema, Effect, FileGrant, HostError, PluginHost, Result};
use serde_json::{json, Value};
use solidcraft_engine::Session;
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

fn main() {
    // SolidCraft 0.6x registers its command families at start-up; the gears need none of CAM.
    // Without this feature (--no-default-features) the tool builds against SolidCraft 0.55.0.
    #[cfg(feature = "register-commands")]
    solidcraft_engine::cmd::install(&[("cam", &[])]);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../package");
    let manifest = craft_plugin::parse_manifest(&std::fs::read(dir.join("plugin.json")).unwrap(), "gears").expect("manifest");
    let wasm = std::fs::read(dir.join("gears.wasm")).unwrap();
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("out dir"));
    let only: Option<String> = std::env::args().nth(2);
    std::fs::create_dir_all(&out).unwrap();
    let cases = [
        ("spur", json!({"type": "spur", "teeth": 24, "bore": 10})),
        ("helical", json!({"type": "helical", "teeth": 22, "bore": 10})),
        ("herringbone", json!({"type": "herringbone", "teeth": 22, "bore": 10})),
        ("bevel", json!({"type": "bevel", "bore": 8})),
        ("hypoid", json!({"type": "hypoid", "bore": 12, "pinion_bore": 6})),
        ("worm", json!({"type": "worm", "bore": 6})),
        ("worm-wheel", json!({"type": "worm-wheel", "bore": 10})),
        ("rack", json!({"type": "rack"})),
        ("internal", json!({"type": "internal"})),
        ("planetary", json!({"type": "planetary"})),
        ("cycloidal", json!({"type": "cycloidal"})),
        ("cycloidal-drive", json!({"type": "cycloidal-drive"})),
    ];
    for (key, params) in cases {
        if only.as_deref().is_some_and(|o| o != key) {
            continue;
        }
        let t = Instant::now();
        let (mut host, result) = craft_plugin_wasm::run(Engine { s: Session::default(), occurrences: vec![] }, &manifest, &wasm, "gear", &params);
        if let Err(e) = result {
            println!("{key}: plugin failed: {e:?}");
            continue;
        }
        let doc = host.s.execute("document.inspect", &json!({})).unwrap();
        let bodies: Vec<String> = doc["bodies"].as_array().unwrap().iter().map(|b| b["name"].as_str().or(b.as_str()).unwrap().to_string()).collect();
        for (i, b) in bodies.iter().enumerate() {
            let path = out.join(format!("{key}.{i}.stl"));
            host.s.execute("file.export", &json!({"path": path.to_string_lossy(), "format": "stl", "bodies": [b], "chord": 0.02})).expect("export");
        }
        println!("{key}: {} bodies {:?} in {:.1} s", bodies.len(), bodies, t.elapsed().as_secs_f64());
    }
}
