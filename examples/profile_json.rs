//! Prints a spur gear's profile as JSON, for tools/make_plugin_icon.py:
//! `cargo run --example profile_json -- <teeth> <root fillet × module>`
use gears::gear::{Mods, SpurGear};

fn main() {
    let mut args = std::env::args().skip(1);
    let teeth: u32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(12);
    let fillet: f64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(0.38);
    let g = SpurGear {
        teeth,
        module: 1.0,
        pressure_angle: 20.0,
        helix_angle: 0.0,
        backlash: 0.0,
        flank_points: 5,
        mods: Mods { root_fillet: fillet, ..Mods::default() },
    };
    let pts = g.profile().expect("valid gear");
    let c = g.circles();
    let body: Vec<String> = pts.iter().map(|p| format!("[{:.5},{:.5}]", p[0], p[1])).collect();
    println!("{{\"pitch\":{},\"root\":{},\"tip\":{},\"points\":[{}]}}", c.pitch, c.root, c.tip, body.join(","));
}
