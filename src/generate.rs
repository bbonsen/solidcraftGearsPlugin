//! Hypoid pairs that mesh: a ring gear whose tooth spaces are cut one at a time by a face-mill
//! cutter (Gleason's Formate method), and a pinion generated from it.
//!
//! The cutter is a ring of blades turning about its own axis: each tooth space is the solid of
//! revolution its blades sweep, a straight-sided slot curved along the face. SolidCraft cuts it
//! with one revolve, patterned round the gear.
//!
//! The pinion is generated as a gear-cutting machine does it: the ring gear is rolled through the
//! pinion blank in mesh, and everything it passes through is removed. What is left cannot overlap
//! the ring gear in any position of the mesh, and it touches the ring gear's flanks where they
//! drive it. It is found section by section, in planes square to the pinion's axis: for each
//! direction about the axis, how far out the material reaches before some position of the ring
//! gear is met. The sections are lofted into the pinion.

use crate::gear::{BevelGear, Frame};
use std::f64::consts::PI;

type V = [f64; 3];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V) -> V {
    mul(a, 1.0 / dot(a, a).sqrt())
}

/// A hypoid ring gear with Formate tooth spaces, in its own frame: axis +z, back face z = 0,
/// tooth space 0 centred on the +x side at mid-face.
#[derive(Clone, Debug)]
pub struct Formate {
    pub gear: BevelGear,
    /// Spiral angle at mid-face, radians.
    pub spiral: f64,
    /// Blade angle (the normal pressure angle), radians.
    pub blade: f64,
    /// Cutter radius to the middle of the blades, mm.
    pub cutter_radius: f64,
    /// The cutter's centre, its axis (out of the teeth) and the direction from its centre to the
    /// middle of the slot: the frame of the revolve.
    pub centre: V,
    pub axis: V,
    pub towards: V,
    /// Width of the slot's bottom (the blades' point width), mm.
    pub point_width: f64,
    /// Half the angle the revolve turns through, radians.
    pub half_sweep: f64,
    /// Height of the blades above the slot's bottom, mm.
    pub blade_height: f64,
}

impl Formate {
    /// `right`: the ring gear's hand. Seen from its teeth side, a right-hand gear's teeth curve
    /// counter-clockwise from the heel in to the toe.
    pub fn new(gear: &BevelGear, spiral: f64, normal_pressure_angle: f64, right: bool) -> Result<Self, (&'static str, String)> {
        let (r, f, a) = (gear.pitch_radius(), gear.face(), gear.cone_distance());
        let cos = gear.pitch_angle().cos();
        let m = gear.module;
        let apex: V = [0.0, 0.0, gear.apex_distance()];
        // The root cone: through the apex and the heel's root circle (on the back face).
        let heel_root: V = [r - 1.25 * m * cos, 0.0, 0.0];
        let g = unit(sub(heel_root, apex));
        let (rm, zm) = gear.mid_pitch_point();
        let mid: V = [rm, 0.0, zm];
        // The middle of the slot's bottom: on the root cone, square below the mid-face pitch point.
        let bottom = add(apex, mul(g, dot(sub(mid, apex), g)));
        let axis = unit(sub(mid, bottom));
        let y: V = [0.0, 1.0, 0.0];
        // The tooth trace at the bottom of the slot runs from the heel (+g) in to the toe; for a
        // right-hand gear it turns towards +y on the way in.
        let s = if right { 1.0 } else { -1.0 };
        let (sb, cb) = spiral.sin_cos();
        let trace_in = add(mul(g, -cb), mul(y, s * sb));
        // The cutter's centre lies square to the trace in the root plane, on the side that makes
        // the teeth curve with the spiral angle growing towards the heel (the concave side of
        // the tooth faces the apex end).
        let across = cross(axis, trace_in);
        let cutter_radius = 0.9 * a;
        let spiral_at = |c: V, along: f64| {
            // The point of the cutter's circle `along` mm on from the slot's bottom.
            let d = sub(bottom, c);
            let w = mul(unit(cross(axis, d)), dot(d, d).sqrt());
            let at = |t: f64| add(c, add(mul(d, (t / cutter_radius).cos()), mul(w, (t / cutter_radius).sin())));
            let p = at(along);
            let tangent = unit(sub(at(along + 1e-3), p));
            let gen = unit(sub(p, apex));
            (dot(sub(p, apex), sub(p, apex)), dot(tangent, gen).abs().min(1.0).acos())
        };
        let grows = |c: V| {
            let (a1, s1) = spiral_at(c, f / 2.0);
            let (a2, s2) = spiral_at(c, -f / 2.0);
            // The spiral angle is larger at whichever end is further from the apex.
            (a1 > a2) == (s1 > s2)
        };
        let plus = add(bottom, mul(across, cutter_radius));
        let minus = add(bottom, mul(across, -cutter_radius));
        let centre = if grows(plus) { plus } else { minus };
        let towards = unit(sub(bottom, centre));
        // The slot is half the mean normal pitch wide at the pitch cone, the mean dedendum up.
        let mean_module = 2.0 * rm / f64::from(gear.teeth);
        let dedendum = dot(sub(mid, bottom), axis);
        let blade = normal_pressure_angle;
        let point_width = PI * mean_module * cb / 2.0 - 2.0 * dedendum * blade.tan();
        if point_width < 0.1 * mean_module {
            return Err(("pressure_angle", "the cutter's blades would meet at the bottom of the tooth space: use a smaller pressure angle or spiral angle".into()));
        }
        // Turn far enough each way to run out past the heel and the toe.
        let half_sweep = (1.3 * f / cutter_radius).min(80f64.to_radians());
        Ok(Formate { gear: gear.clone(), spiral, blade, cutter_radius, centre, axis, towards, point_width, half_sweep, blade_height: 4.0 * m })
    }

    pub fn teeth(&self) -> u32 {
        self.gear.teeth
    }

    /// The blank's meridian, (radius, height above the back face), counter-clockwise: the back
    /// face, the back cone, the face (tip) cone, the front cone and the hub over the toe.
    pub fn blank(&self) -> Vec<[f64; 2]> {
        let b = &self.gear;
        let (sin, cos) = b.pitch_angle().sin_cos();
        let (r, m, f) = (b.pitch_radius(), b.module, b.face());
        let z0 = b.back_offset();
        let (rt, zt, mt) = (r - f * sin, f * cos, b.toe_module());
        vec![
            [0.0, 0.0],
            [r - 1.25 * m * cos, 0.0],
            [r + m * cos, m * sin - z0],
            [rt + mt * cos, zt + mt * sin - z0],
            [rt - 1.25 * mt * cos, zt - 1.25 * mt * sin - z0],
            [0.0, zt - 1.25 * mt * sin - z0],
        ]
    }

    /// The slot's section in the revolve's sketch (x out from the cutter's axis along `towards`,
    /// y along its axis from the slot's bottom), `widen` mm wider than the slot.
    pub fn slot(&self, widen: f64) -> Vec<[f64; 2]> {
        let (rc, w, h, t) = (self.cutter_radius, (self.point_width + widen) / 2.0, self.blade_height, self.blade.tan());
        // From a little below the bottom, so the cut leaves no skin on the root cone.
        let b = -0.02 * self.gear.module;
        vec![[rc - w - b * t, b], [rc + w + b * t, b], [rc + w + h * t, h], [rc - w - h * t, h]]
    }

    /// Whether `p` (the gear's frame) is in tooth space 0, `widen` mm wider and `raise` mm shallower.
    fn in_slot0(&self, p: V, widen: f64, raise: f64) -> bool {
        let q = sub(p, self.centre);
        let h = dot(q, self.axis);
        if h < raise || h > self.blade_height {
            return false;
        }
        let flat = sub(q, mul(self.axis, h));
        let side = cross(self.axis, self.towards);
        if dot(flat, side).atan2(dot(flat, self.towards)).abs() > self.half_sweep {
            return false;
        }
        let rho = dot(flat, flat).sqrt();
        let half = (self.point_width + widen) / 2.0 + h * self.blade.tan();
        (rho - self.cutter_radius).abs() <= half
    }

    /// Whether `p` is in some tooth space.
    pub fn in_slot(&self, p: V, widen: f64, raise: f64) -> bool {
        let pitch = 2.0 * PI / f64::from(self.teeth());
        let a = p[1].atan2(p[0]);
        let k0 = (a / pitch).round();
        // A slot curves through about a pitch over the face: try the nearest few.
        (-3..=3).any(|k| {
            let turn = -(k0 + f64::from(k)) * pitch;
            let (s, c) = turn.sin_cos();
            self.in_slot0([p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]], widen, raise)
        })
    }

    /// Whether `p` is inside the blank with its tip cone `extra` mm further out (along the back
    /// cone), between heights `from` and `to`, ignoring the back and front cones.
    fn in_blank(&self, p: V, extra: f64, from: f64, to: f64) -> bool {
        let b = &self.gear;
        if p[2] < from || p[2] > to {
            return false;
        }
        let s = (b.apex_distance() - p[2]) / b.apex_distance();
        p[0].hypot(p[1]) <= b.projected(b.module + extra) * s
    }

    /// Whether `p` is inside the gear as built, its slots `backlash` mm wider.
    pub fn contains(&self, p: V, backlash: f64) -> bool {
        let b = &self.gear;
        self.in_blank(p, 0.0, 0.0, b.axial_length()) && b.kept(p[0].hypot(p[1]), p[2]) && !self.in_slot(p, backlash, 0.0)
    }
}

/// Which way (along the ring gear's +y) the pinion's axis is offset for a ring gear of hand
/// `right`: the side that makes the pinion's spiral angle the gear's plus the offset angle, as
/// the pair is sized (and as hypoid pairs are made: a larger, stronger pinion).
pub fn offset_side(right: bool) -> f64 {
    if right {
        -1.0
    } else {
        1.0
    }
}

/// A solid that turns about its z axis in mesh with a pinion.
pub trait Solid {
    fn contains(&self, p: V) -> bool;
    /// No point is further than this from its axis.
    fn reach(&self) -> f64;
    /// The heights it spans.
    fn span(&self) -> (f64, f64);
}

/// The ring gear as a cutter for its pinion: teeth thickened by `backlash` (so the pinion's are
/// thinned by as much), a quarter module taller (the pinion's root clearance), the slots a
/// quarter module shallower (its tip clearance), and `extend` mm longer at each end.
pub struct Cutter<'a> {
    pub gear: &'a Formate,
    pub backlash: f64,
    pub extend: f64,
}

impl Solid for Cutter<'_> {
    fn contains(&self, p: V) -> bool {
        let (lo, hi) = self.span();
        let m = self.gear.gear.module;
        self.gear.in_blank(p, 0.25 * m, lo, hi) && !self.gear.in_slot(p, -self.backlash, 0.25 * m)
    }
    fn reach(&self) -> f64 {
        let b = &self.gear.gear;
        b.projected(1.25 * b.module) * (b.apex_distance() + self.extend) / b.apex_distance()
    }
    fn span(&self) -> (f64, f64) {
        (-self.extend, self.gear.gear.axial_length() + self.extend)
    }
}

/// A generated pinion: its sections square to its axis, at heights above its back face.
pub struct Generated {
    pub heights: Vec<f64>,
    pub sections: Vec<Vec<[f64; 2]>>,
}

/// How finely to generate.
#[derive(Clone, Copy)]
pub struct Fineness {
    /// Sections along the axis, both ends included.
    pub stations: usize,
    /// Directions per tooth in each section.
    pub per_tooth: usize,
    /// Positions of the mesh per pinion tooth, before refining.
    pub steps_per_tooth: usize,
}

impl Fineness {
    pub const PLUGIN: Fineness = Fineness { stations: 15, per_tooth: 48, steps_per_tooth: 16 };
}

/// The pinion `pinion`, placed against the ring gear by `frame` (the pinion's own frame in the
/// ring gear's), generated by `cutter`. The ring gear turns `pinion.teeth / gear_teeth` of a turn
/// for each turn of the pinion, the other way at the contact.
pub fn generate_pinion(cutter: &dyn Solid, gear_teeth: u32, pinion: &BevelGear, frame: &Frame, fine: Fineness) -> Result<Generated, (&'static str, String)> {
    let z1 = pinion.teeth;
    let pitch = 2.0 * PI / f64::from(z1);
    let ratio = f64::from(z1) / f64::from(gear_teeth);
    let m = pinion.module;
    let len = pinion.axial_length();
    let apex = pinion.apex_distance();
    let (tip0, low0) = (pinion.projected(m), pinion.projected(-1.6 * m));
    let n = fine.per_tooth;
    let mut heights = Vec::with_capacity(fine.stations);
    let mut sections = Vec::with_capacity(fine.stations);
    // Each section's turn against the last, so the points follow the teeth along the face.
    let mut turned = 0.0;
    let mut previous: Option<Vec<f64>> = None;
    for k in 0..fine.stations {
        let z = len * k as f64 / (fine.stations - 1) as f64;
        let s = (apex - z) / apex;
        let (hi, lo) = (tip0 * s, low0 * s);
        let radii: Vec<f64> = (0..n).map(|j| envelope(cutter, frame, ratio, pitch * j as f64 / n as f64, z, lo, hi, pitch / fine.steps_per_tooth as f64)).collect();
        if radii.iter().any(|&r| r <= lo + 1e-9) {
            return Err(("offset", "the ring gear cuts into the pinion's body: try a smaller offset or spiral angle, or more pinion teeth".into()));
        }
        if let Some(prev) = &previous {
            turned += best_shift(prev, &radii, pitch);
        }
        // The section's outline, sampled from `turned` on (periodic in the tooth pitch).
        let at = |a: f64| {
            let u = (a / pitch).rem_euclid(1.0) * n as f64;
            let (i, t) = (u.floor() as usize % n, u - u.floor());
            radii[i] * (1.0 - t) + radii[(i + 1) % n] * t
        };
        let mut pts = Vec::with_capacity(n * z1 as usize);
        for t in 0..z1 {
            for j in 0..n {
                let a = turned + pitch * (f64::from(t) + j as f64 / n as f64);
                let r = at(a);
                pts.push([r * a.cos(), r * a.sin()]);
            }
        }
        heights.push(z);
        sections.push(pts);
        previous = Some(radii);
    }
    Ok(Generated { heights, sections })
}

/// The turn (radians, within half a pitch) that best lays `next`'s tooth on `prev`'s; both
/// sampled evenly over one pitch from angle 0.
fn best_shift(prev: &[f64], next: &[f64], pitch: f64) -> f64 {
    let n = prev.len();
    let cost = |shift: f64| {
        (0..n)
            .map(|j| {
                let u = (j as f64 + shift * n as f64 / pitch).rem_euclid(n as f64);
                let (i, t) = (u.floor() as usize % n, u - u.floor());
                let r = next[i] * (1.0 - t) + next[(i + 1) % n] * t;
                (r - prev[j]).powi(2)
            })
            .sum::<f64>()
    };
    let mut best = (0.0, cost(0.0));
    for i in -(n as i64) / 2..=(n as i64) / 2 {
        let s = pitch * i as f64 / n as f64;
        let c = cost(s);
        if c < best.1 {
            best = (s, c);
        }
    }
    let (mut c, mut h) = (best.0, pitch / n as f64);
    for _ in 0..20 {
        h *= 0.5;
        for s in [c - h, c + h] {
            let v = cost(s);
            if v < best.1 {
                best = (s, v);
                c = s;
            }
        }
    }
    best.0
}

/// How far out the pinion's material reaches in direction `theta` (its own frame) at height `z`:
/// between `lo` and `hi`, the nearest any position of the mesh brings the cutter.
#[allow(clippy::too_many_arguments)]
fn envelope(cutter: &dyn Solid, frame: &Frame, ratio: f64, theta: f64, z: f64, lo: f64, hi: f64, step: f64) -> f64 {
    let (span, reach) = (cutter.span(), cutter.reach());
    // The cutter's frame point for the pinion's point at radius r once the pinion has turned psi.
    let point = |psi: f64, r: f64| {
        let a = theta + psi;
        let w = frame.apply([r * a.cos(), r * a.sin(), z]);
        // The ring gear turns the other way: phi = -psi * z1 / z2; its own coordinates are w
        // turned back by phi.
        let (sn, cs) = (psi * ratio).sin_cos();
        [w[0] * cs - w[1] * sn, w[0] * sn + w[1] * cs, w[2]]
    };
    // The first radius out from `lo`, below `limit`, where the cutter is met; `limit` if none.
    let first = |psi: f64, limit: f64| -> f64 {
        let (a, b) = (point(psi, lo), point(psi, limit));
        // Far from the cutter: both ends past one end of it, or the segment wide of its reach.
        if (a[2] < span.0 && b[2] < span.0) || (a[2] > span.1 && b[2] > span.1) {
            return limit;
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let u = (-(a[0] * dx + a[1] * dy) / (dx * dx + dy * dy).max(1e-300)).clamp(0.0, 1.0);
        if (a[0] + u * dx).hypot(a[1] + u * dy) > reach {
            return limit;
        }
        let n = 24;
        let mut prev = lo;
        for i in 0..=n {
            let r = lo + (limit - lo) * i as f64 / n as f64;
            if cutter.contains(point(psi, r)) {
                if i == 0 {
                    return lo;
                }
                let (mut out, mut inn) = (prev, r);
                for _ in 0..14 {
                    let mid = 0.5 * (out + inn);
                    if cutter.contains(point(psi, mid)) {
                        inn = mid;
                    } else {
                        out = mid;
                    }
                }
                return out;
            }
            prev = r;
        }
        limit
    };
    let mut best = hi;
    let mut at = None;
    let steps = (2.0 * PI / step).ceil() as usize;
    for i in 0..steps {
        let psi = -PI + 2.0 * PI * i as f64 / steps as f64;
        let r = first(psi, best);
        if r < best {
            best = r;
            at = Some(psi);
        }
    }
    // Refine about the closest position: the true one lies within a step of it.
    if let Some(mut c) = at {
        let mut h = step;
        for _ in 0..12 {
            h *= 0.5;
            for psi in [c - h, c + h] {
                let r = first(psi, best);
                if r < best {
                    best = r;
                    c = psi;
                }
            }
        }
    }
    best
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::gear::{bevel_pair_frame, Hypoid};

    pub(crate) struct Pair {
        pub gear: Formate,
        pub pinion: BevelGear,
        pub frame: Frame,
        pub made: Generated,
        pub backlash: f64,
    }

    pub(crate) fn pair(spiral: f64, offset: f64, right: bool, backlash: f64, fine: Fineness) -> Result<Pair, (&'static str, String)> {
        let h = Hypoid { gear_teeth: 37, pinion_teeth: 11, module: 2.0, pressure_angle: 20.0, spiral_angle: spiral, offset, backlash, flank_points: 10, face_width: 0.0 };
        let (g, p) = h.members()?;
        let gear = Formate::new(&g.bevel, spiral.to_radians(), 20f64.to_radians(), right)?;
        let frame = bevel_pair_frame(&g.bevel, &p.bevel, offset * offset_side(right), 0.0, 0.0);
        let cutter = Cutter { gear: &gear, backlash, extend: 0.3 * g.bevel.face() };
        let made = generate_pinion(&cutter, 37, &p.bevel, &frame, fine)?;
        Ok(Pair { gear, pinion: p.bevel, frame, made, backlash })
    }

    /// Points on the pinion's tooth surfaces: every section, and half way between neighbours.
    fn pinion_surface(p: &Pair) -> Vec<[f64; 3]> {
        let g = &p.made;
        let mut out = Vec::new();
        for k in 0..g.sections.len() {
            out.extend(g.sections[k].iter().map(|q| [q[0], q[1], g.heights[k]]));
            if k + 1 < g.sections.len() {
                out.extend(g.sections[k].iter().zip(&g.sections[k + 1]).map(|(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (g.heights[k] + g.heights[k + 1]) / 2.0]));
            }
        }
        out.retain(|q| p.pinion.kept(q[0].hypot(q[1]), q[2]));
        out
    }

    /// Pinion points inside the ring gear with the pinion turned `psi` (and the gear with it),
    /// and the pinion turned a further `extra` on its own.
    fn inside(p: &Pair, pts: &[[f64; 3]], psi: f64, extra: f64) -> usize {
        let ratio = f64::from(p.pinion.teeth) / f64::from(p.gear.teeth());
        let (s, c) = (psi + extra).sin_cos();
        let (sg, cg) = (psi * ratio).sin_cos();
        pts.iter()
            .filter(|q| {
                let w = p.frame.apply([q[0] * c - q[1] * s, q[0] * s + q[1] * c, q[2]]);
                p.gear.contains([w[0] * cg - w[1] * sg, w[0] * sg + w[1] * cg, w[2]], p.backlash)
            })
            .count()
    }

    const TEST: Fineness = Fineness { stations: 11, per_tooth: 40, steps_per_tooth: 12 };

    #[test]
    fn a_generated_hypoid_pinion_never_enters_the_ring_gear_and_keeps_its_teeth() {
        for (spiral, offset, right) in [(30.0, 8.0, true), (30.0, 8.0, false), (0.0, 0.0, true), (35.0, 12.0, true), (15.0, 4.0, false)] {
            let p = pair(spiral, offset, right, 0.1, TEST).unwrap();
            let pts = pinion_surface(&p);
            // Positions the generator never sampled, over a whole turn.
            let worst = (0..331).map(|i| inside(&p, &pts, -PI + 2.0 * PI * f64::from(i) / 331.0 + 0.00123, 0.0)).max().unwrap();
            // And the teeth are whole: at mid-face they reach the tip cone, and the tooth fills
            // a fair share of the pitch circle.
            let k = p.made.sections.len() / 2;
            let z = p.made.heights[k];
            let s = (p.pinion.apex_distance() - z) / p.pinion.apex_distance();
            let (tip, pitch_r) = (p.pinion.projected(p.pinion.module) * s, p.pinion.projected(0.0) * s);
            let radii: Vec<f64> = p.made.sections[k].iter().map(|q| q[0].hypot(q[1])).collect();
            let top = radii.iter().cloned().fold(0.0, f64::max);
            let share = radii.iter().filter(|&&r| r >= pitch_r).count() as f64 / radii.len() as f64;
            println!("spiral {spiral} offset {offset} right {right}: inside {worst}, tip {top:.2} of {tip:.2}, share at pitch {share:.2}");
            assert_eq!(worst, 0, "spiral {spiral} offset {offset} right {right}: pinion points inside the ring gear");
            assert!(top > tip - 0.3 * p.pinion.module, "spiral {spiral} offset {offset} right {right}: tips cut down to {top:.2} of {tip:.2}");
            assert!(share > 0.3, "spiral {spiral} offset {offset} right {right}: teeth thin at the pitch circle ({share:.2} of the pitch)");
        }
    }

    #[test]
    fn a_generated_hypoid_pinion_touches_the_ring_gear_within_its_backlash() {
        for (spiral, offset, right) in [(30.0, 8.0, true), (35.0, 12.0, false)] {
            let p = pair(spiral, offset, right, 0.1, TEST).unwrap();
            let pts = pinion_surface(&p);
            let positions: Vec<f64> = (0..120).map(|i| -PI + 2.0 * PI * f64::from(i) / 120.0).collect();
            let rm = p.pinion.mid_pitch_point().0;
            for dir in [1.0, -1.0] {
                let free = (1..800).map(|i| f64::from(i) * 0.0005).find(|&a| positions.iter().any(|&psi| inside(&p, &pts, psi, dir * a) > 0)).unwrap();
                let play = free * rm;
                println!("spiral {spiral} offset {offset} dir {dir}: play {play:.3} mm");
                // Each member thinned by 0.1 mm: about 0.2 to 0.3 mm of arc together.
                assert!(play > 0.1 && play < 0.4, "spiral {spiral} offset {offset} dir {dir}: play {play:.3} mm");
            }
        }
    }
}
#[cfg(test)]
mod timing {
    #[test]
    #[ignore]
    fn time_plugin_fineness() {
        let t = std::time::Instant::now();
        let p = super::tests::pair(30.0, 8.0, true, 0.1, super::Fineness::PLUGIN).unwrap();
        println!("generated {} sections of {} points in {:?}", p.made.sections.len(), p.made.sections[0].len(), t.elapsed());
    }
}
