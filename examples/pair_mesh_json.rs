//! Prints a bevel or hypoid pair as SolidCraft sweeps it (stations of each member's section, in
//! the gear's frame) for tools/preview_pair.py:
//! `cargo run --example pair_mesh_json -- bevel 20 40` or `-- hypoid 37 11 30 8`
use gears::gear::{bevel_pair_frame, BevelGear, Frame, Hypoid};

fn stations(b: &BevelGear, twist: f64, frame: Option<&Frame>, steps: usize) -> String {
    let section = b.profile().expect("valid gear");
    let l = b.axial_length();
    let rings: Vec<String> = (0..=steps)
        .map(|k| {
            let f = k as f64 / steps as f64;
            let s = 1.0 - (1.0 - b.toe_scale()) * f;
            let (sn, cs) = (twist * f).sin_cos();
            let pts: Vec<String> = section
                .iter()
                .map(|v| {
                    let p = [s * (v[0] * cs - v[1] * sn), s * (v[0] * sn + v[1] * cs), f * l];
                    let w = frame.map_or(p, |fr| fr.apply(p));
                    // A fourth value: 1 where the back and front cone trims keep the point.
                    let kept = u8::from(b.kept(p[0].hypot(p[1]), p[2]));
                    format!("[{:.4},{:.4},{:.4},{kept}]", w[0], w[1], w[2])
                })
                .collect();
            format!("[{}]", pts.join(","))
        })
        .collect();
    format!("[{}]", rings.join(","))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: f64| a.get(i).and_then(|x| x.parse().ok()).unwrap_or(d);
    if a.first().map(String::as_str) == Some("hypoid") {
        let h = Hypoid { gear_teeth: n(1, 37.0) as u32, pinion_teeth: n(2, 11.0) as u32, module: 2.0, pressure_angle: 20.0,
            spiral_angle: n(3, 30.0), offset: n(4, 8.0), backlash: 0.1, flank_points: 6, face_width: 0.0 };
        let (g, p) = h.members().expect("valid pair");
        let (gt, pt) = (g.twist, -p.twist);
        let fr = bevel_pair_frame(&g.bevel, &p.bevel, h.offset, gt, pt);
        println!("{{\"gear\":{},\"mate\":{}}}", stations(&g.bevel, gt, None, 16), stations(&p.bevel, pt, Some(&fr), 16));
    } else {
        let g = BevelGear { teeth: n(1, 20.0) as u32, mate_teeth: n(2, 40.0) as u32, module: 2.0, pressure_angle: 20.0, backlash: 0.1, flank_points: 6, face_width: 0.0 };
        let m = BevelGear { teeth: g.mate_teeth, mate_teeth: g.teeth, face_width: g.face(), ..g.clone() };
        let fr = bevel_pair_frame(&g, &m, 0.0, 0.0, 0.0);
        println!("{{\"gear\":{},\"mate\":{}}}", stations(&g, 0.0, None, 16), stations(&m, 0.0, Some(&fr), 16));
    }
}
