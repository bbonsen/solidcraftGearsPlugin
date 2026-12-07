//! Involute spur gear geometry. Pure math, no host calls, so it is tested natively.

use std::f64::consts::PI;

/// Inputs of a standard (unshifted, full-depth) involute spur or helical gear. Lengths in mm.
/// For a helical gear, `module`, `pressure_angle` and `backlash` are normal-plane values (what
/// a hob or catalogue gives); the profile is drawn in the transverse plane.
#[derive(Clone, Debug)]
pub struct SpurGear {
    pub teeth: u32,
    /// Normal module.
    pub module: f64,
    /// Normal pressure angle in degrees.
    pub pressure_angle: f64,
    /// Helix angle in degrees; 0 for a spur gear.
    pub helix_angle: f64,
    /// Normal circular backlash at the pitch circle, removed from tooth thickness (mm).
    pub backlash: f64,
    /// Points along each flank (more = smoother, slower).
    pub flank_points: u32,
    /// Profile shift, root fillet and tip relief.
    pub mods: Mods,
}

/// Tooth profile modifications for involute gears. All zero is the standard tooth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mods {
    /// Profile shift coefficient x (normal): the tooth moves out by x × module.
    pub shift: f64,
    /// Root fillet radius as a multiple of the (normal) module; 0 leaves a sharp corner.
    pub root_fillet: f64,
    /// Material removed from each flank at the tip, mm.
    pub tip_relief: f64,
    /// How far down from the tip the relief starts, as a fraction of the addendum; 0 means 0.5.
    pub relief_length: f64,
}

impl Mods {
    pub fn validate(&self, module: f64) -> Result<(), (&'static str, String)> {
        if !(self.shift.is_finite() && (-0.6..=1.2).contains(&self.shift)) {
            return Err(("profile_shift", "must be -0.6..=1.2".into()));
        }
        if !(self.root_fillet.is_finite() && (0.0..=0.6).contains(&self.root_fillet)) {
            return Err(("root_fillet", "must be 0..=0.6 (× module)".into()));
        }
        if !(self.tip_relief.is_finite() && self.tip_relief >= 0.0 && self.tip_relief <= 0.2 * module) {
            return Err(("tip_relief", format!("must be 0..={:.3} mm (0.2 × module)", 0.2 * module)));
        }
        if !(self.relief_length.is_finite() && (0.0..=1.0).contains(&self.relief_length)) {
            return Err(("relief_length", "must be 0..=1 (fraction of the addendum; 0 means 0.5)".into()));
        }
        Ok(())
    }

    fn relief_fraction(&self) -> f64 {
        if self.relief_length > 0.0 { self.relief_length } else { 0.5 }
    }
}

/// Key circles of the gear, all radii in mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Circles {
    pub pitch: f64,
    pub base: f64,
    pub tip: f64,
    pub root: f64,
}

pub const MIN_TEETH: u32 = 6;
pub const MAX_TEETH: u32 = 150;

fn inv(alpha: f64) -> f64 {
    alpha.tan() - alpha
}

impl SpurGear {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        if !(MIN_TEETH..=MAX_TEETH).contains(&self.teeth) {
            return Err(("teeth", format!("must be {MIN_TEETH}..={MAX_TEETH}")));
        }
        if !(self.module.is_finite() && self.module >= 0.1 && self.module <= 50.0) {
            return Err(("module", "must be 0.1..=50 mm".into()));
        }
        if !(self.pressure_angle.is_finite() && (10.0..=35.0).contains(&self.pressure_angle)) {
            return Err(("pressure_angle", "must be 10..=35 degrees".into()));
        }
        if !(self.backlash.is_finite() && self.backlash >= 0.0 && self.backlash < self.module) {
            return Err(("backlash", "must be at least 0 and smaller than the module".into()));
        }
        if !(self.helix_angle.is_finite() && (0.0..=45.0).contains(&self.helix_angle)) {
            return Err(("helix_angle", "must be 0..=45 degrees".into()));
        }
        if !(2..=40).contains(&self.flank_points) {
            return Err(("flank_points", "must be 2..=40".into()));
        }
        self.mods.validate(self.module)
    }

    fn cos_helix(&self) -> f64 {
        self.helix_angle.to_radians().cos()
    }

    /// Module in the transverse plane (equals `module` for a spur gear).
    pub fn transverse_module(&self) -> f64 {
        self.module / self.cos_helix()
    }

    /// Pressure angle in the transverse plane, radians.
    pub fn transverse_pressure_angle(&self) -> f64 {
        (self.pressure_angle.to_radians().tan() / self.cos_helix()).atan()
    }

    /// How far the profile turns over `face_width` mm of a helical gear, radians.
    pub fn twist(&self, face_width: f64) -> f64 {
        face_width * self.helix_angle.to_radians().tan() / self.circles().pitch
    }

    pub fn circles(&self) -> Circles {
        let pitch = self.transverse_module() * f64::from(self.teeth) / 2.0;
        Circles {
            pitch,
            base: pitch * self.transverse_pressure_angle().cos(),
            tip: pitch + self.module * (1.0 + self.mods.shift),
            root: pitch - self.module * (1.25 - self.mods.shift),
        }
    }

    /// Fewest teeth that avoid undercut at this profile shift: 2·cosβ·(1 − x) / sin²αt
    /// (2 / sin²α for an unshifted spur gear).
    pub fn min_teeth_without_undercut(&self) -> f64 {
        2.0 * self.cos_helix() * (1.0 - self.mods.shift) / self.transverse_pressure_angle().sin().powi(2)
    }

    /// The profile shift that just avoids undercut for this tooth count.
    pub fn shift_to_avoid_undercut(&self) -> f64 {
        1.0 - f64::from(self.teeth) * self.transverse_pressure_angle().sin().powi(2) / (2.0 * self.cos_helix())
    }

    /// Operating centre distance with a mate of `teeth` and profile shift `shift` (same module,
    /// pressure angle and helix): solves inv αw = inv αt + 2·tanαn·(x1 + x2) / (z1 + z2).
    pub fn centre_distance_with(&self, teeth: u32, shift: f64) -> f64 {
        let at = self.transverse_pressure_angle();
        let z = f64::from(self.teeth + teeth);
        let target = inv(at) + 2.0 * self.pressure_angle.to_radians().tan() * (self.mods.shift + shift) / z;
        // inv is increasing on (0, π/2): bisect.
        let (mut lo, mut hi) = (1e-6, PI / 2.0 - 1e-6);
        for _ in 0..200 {
            let mid = (lo + hi) / 2.0;
            if inv(mid) < target { lo = mid } else { hi = mid }
        }
        self.transverse_module() * z / 2.0 * at.cos() / lo.cos()
    }

    /// Closed profile, counter-clockwise, gear centred on the origin with tooth 0 on +X.
    /// The last point is not repeated; the caller closes the loop.
    pub fn profile(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        let c = self.circles();
        let backlash = self.backlash / self.cos_helix();
        // Transverse thickness at the pitch circle: mt·(π/2 + 2x·tanαn), less backlash.
        let shift_gain = 2.0 * self.mods.shift * self.pressure_angle.to_radians().tan() * self.transverse_module();
        let half_pitch = (PI * self.transverse_module() / 2.0 + shift_gain - backlash) / (2.0 * c.pitch);
        let alpha = self.transverse_pressure_angle();
        let n = self.flank_points as usize;
        let mut radii = flank_radii(&c, n);
        // Tip relief starts at an exact radius, with extra points over its length.
        let relief_start = c.tip - self.mods.relief_fraction() * (c.tip - c.pitch);
        if self.mods.tip_relief > 0.0 {
            let start = relief_start.max(c.root.max(c.base));
            radii.extend((0..4).map(|i| start + (c.tip - start) * f64::from(i) / 4.0));
            radii.sort_by(f64::total_cmp);
            radii.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        }
        let mut flank = involute_flank_radii(&c, alpha, half_pitch, &radii)?;
        if self.mods.tip_relief > 0.0 {
            let start = relief_start.max(c.root.max(c.base));
            for (r, psi) in flank.iter_mut() {
                if *r > start {
                    *psi -= self.mods.tip_relief * (*r - start) / (c.tip - start) / *r;
                }
            }
            if flank.last().is_some_and(|f| f.1 <= 0.0) {
                return Err(("tip_relief", "removes the whole tip; use less relief".into()));
            }
        }
        if self.mods.root_fillet > 0.0 {
            flank = root_fillet(&flank, c.root, self.mods.root_fillet * self.module, f64::from(self.teeth))?;
        }
        assemble(self.teeth, &flank, 0.0)
    }
}

/// One side of a tooth from the root circle to the tip circle, as (radius, half angle):
/// the tooth spans `centre ± half angle` at that radius.
pub type Flank = Vec<(f64, f64)>;

/// An involute flank for `circles`, with transverse pressure angle `alpha` (radians) and half
/// the tooth's angular thickness at the pitch circle `half_pitch`. Below the base circle the
/// flank runs radially to the root.
pub fn involute_flank(c: &Circles, alpha: f64, half_pitch: f64, n: usize) -> Result<Flank, (&'static str, String)> {
    involute_flank_radii(c, alpha, half_pitch, &flank_radii(c, n))
}

/// The radii `involute_flank` samples: `n` from the larger of root and base up to the tip,
/// closer together near the base where the involute curves most.
pub fn flank_radii(c: &Circles, n: usize) -> Vec<f64> {
    let start = c.root.max(c.base);
    (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            start + (c.tip - start) * t * t
        })
        .collect()
}

/// An involute flank at the given radii (each at least the base circle and rising), with a
/// radial segment from the root when the root lies inside the base circle.
pub fn involute_flank_radii(c: &Circles, alpha: f64, half_pitch: f64, radii: &[f64]) -> Result<Flank, (&'static str, String)> {
    let psi_base = half_pitch + inv(alpha);
    let psi = |r: f64| psi_base - inv((c.base / r).clamp(-1.0, 1.0).acos());
    if psi(c.tip) <= 0.0 {
        return Err(("teeth", "teeth come to a point at the tip circle; use more teeth, less profile shift or a smaller pressure angle".into()));
    }
    let mut flank = Vec::with_capacity(radii.len() + 1);
    if c.root < c.base {
        flank.push((c.root, psi_base));
    }
    flank.extend(radii.iter().map(|&r| (r, psi(r))));
    Ok(flank)
}

/// Replaces a flank's sharp root corner with an arc of radius `rho` tangent to the flank and
/// to the root circle. `teeth` bounds the room in the tooth space.
pub fn root_fillet(flank: &[(f64, f64)], root: f64, rho: f64, teeth: f64) -> Result<Flank, (&'static str, String)> {
    let xy = |(r, p): (f64, f64)| [r * p.cos(), r * p.sin()];
    let too_big = || ("root_fillet", "the root fillet does not fit; use a smaller one".to_string());
    for i in 0..flank.len().saturating_sub(1).min(8) {
        let (a, b) = (xy(flank[i]), xy(flank[i + 1]));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 1e-12 {
            continue;
        }
        // Unit normal pointing into the tooth space (larger angle).
        let n = [-dy / len, dx / len];
        let d0 = n[0] * a[0] + n[1] * a[1];
        // Centre C: |C| = root + ρ and n·C = d0 + ρ.
        let k = (d0 + rho) / (root + rho);
        if !(-1.0..=1.0).contains(&k) {
            return Err(too_big());
        }
        let theta = n[1].atan2(n[0]) - k.acos();
        let centre = [(root + rho) * theta.cos(), (root + rho) * theta.sin()];
        let t_line = [centre[0] - rho * n[0], centre[1] - rho * n[1]];
        let u = ((t_line[0] - a[0]) * dx + (t_line[1] - a[1]) * dy) / (len * len);
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        if theta >= PI / teeth - 1e-6 {
            return Err(too_big());
        }
        // Arc from the root circle's tangent point up to the flank's.
        // The root circle's tangent point lies straight in from the centre.
        let a0 = theta + PI;
        let a1 = (t_line[1] - centre[1]).atan2(t_line[0] - centre[0]);
        let mut sweep = a1 - a0;
        while sweep > PI {
            sweep -= 2.0 * PI;
        }
        while sweep < -PI {
            sweep += 2.0 * PI;
        }
        let steps = 6;
        let mut out: Flank = (0..steps)
            .map(|j| {
                let a = a0 + sweep * f64::from(j) / f64::from(steps);
                let p = [centre[0] + rho * a.cos(), centre[1] + rho * a.sin()];
                (p[0].hypot(p[1]), p[1].atan2(p[0]))
            })
            .collect();
        let r_t = t_line[0].hypot(t_line[1]);
        out.push((r_t, t_line[1].atan2(t_line[0])));
        out.extend(flank.iter().copied().filter(|f| f.0 > r_t + 1e-9));
        return Ok(out);
    }
    Err(too_big())
}

/// Points on an arc land strictly between angles `a0` and `a1` at radius `r`: at least two, and
/// one per 4 degrees, so long lands (worm threads) stay round.
fn land(out: &mut Vec<[f64; 2]>, r: f64, a0: f64, a1: f64) {
    let n = (((a1 - a0).abs() / 4f64.to_radians()).ceil() as usize).clamp(2, 180);
    for j in 1..=n {
        let a = a0 + (a1 - a0) * j as f64 / (n + 1) as f64;
        out.push([r * a.cos(), r * a.sin()]);
    }
}

/// `teeth` copies of a symmetric tooth with `flank` (root to tip), the first centred at angle
/// `rotation`, joined by tip and root lands. Counter-clockwise; last point not repeated.
pub fn assemble(teeth: u32, flank: &[(f64, f64)], rotation: f64) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
    let (Some(&(r_root, psi_root)), Some(&(r_tip, psi_tip))) = (flank.first(), flank.last()) else {
        return Err(("flank_points", "a flank needs points".into()));
    };
    let step = 2.0 * PI / f64::from(teeth);
    if psi_tip <= 0.0 {
        return Err(("teeth", "teeth come to a point at the tip circle".into()));
    }
    if 2.0 * psi_root >= step {
        return Err(("teeth", "no gap is left between teeth at the root circle".into()));
    }
    let pt = |r: f64, a: f64| [r * a.cos(), r * a.sin()];
    let mut out = Vec::new();
    for k in 0..teeth {
        let th = rotation + step * f64::from(k);
        out.extend(flank.iter().map(|&(r, p)| pt(r, th - p)));
        land(&mut out, r_tip, th - psi_tip, th + psi_tip);
        out.extend(flank.iter().rev().map(|&(r, p)| pt(r, th + p)));
        land(&mut out, r_root, th + psi_root, th + step - psi_root);
    }
    Ok(out)
}

/// A straight bevel gear for shafts at 90 degrees, given at its large (heel) end. The teeth are
/// Tredgold's approximation: the heel profile is that of a spur gear with z / cos(pitch angle)
/// teeth on the back cone, laid into the plane square to the axis; from there every point runs
/// straight towards the cone apex.
#[derive(Clone, Debug)]
pub struct BevelGear {
    pub teeth: u32,
    pub mate_teeth: u32,
    /// Module at the heel.
    pub module: f64,
    pub pressure_angle: f64,
    pub backlash: f64,
    pub flank_points: u32,
    /// Face width along the pitch cone, mm; 0 picks a third of the cone distance.
    pub face_width: f64,
}

impl BevelGear {
    fn spur(&self, teeth: u32) -> SpurGear {
        SpurGear {
            teeth,
            module: self.module,
            pressure_angle: self.pressure_angle,
            helix_angle: 0.0,
            backlash: self.backlash,
            flank_points: self.flank_points,
            mods: Mods::default(),
        }
    }

    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        self.spur(self.teeth).validate()?;
        if !(MIN_TEETH..=MAX_TEETH).contains(&self.mate_teeth) {
            return Err(("mate_teeth", format!("must be {MIN_TEETH}..={MAX_TEETH}")));
        }
        if !(self.face_width.is_finite() && self.face_width >= 0.0 && self.face_width <= self.cone_distance() / 2.0) {
            return Err(("face_width", format!("must be 0 (automatic) up to {:.3} mm, half the cone distance", self.cone_distance() / 2.0)));
        }
        Ok(())
    }

    /// Pitch cone angle δ, radians.
    pub fn pitch_angle(&self) -> f64 {
        f64::from(self.teeth).atan2(f64::from(self.mate_teeth))
    }

    pub fn pitch_radius(&self) -> f64 {
        self.module * f64::from(self.teeth) / 2.0
    }

    /// Distance from the heel's pitch circle to the apex along the pitch cone.
    pub fn cone_distance(&self) -> f64 {
        self.pitch_radius() / self.pitch_angle().sin()
    }

    /// Face width actually used.
    pub fn face(&self) -> f64 {
        if self.face_width > 0.0 {
            self.face_width
        } else {
            self.cone_distance() / 3.0
        }
    }

    /// Where the flat back face sits, axially from the heel's pitch circle: at the heel's root
    /// circle, −1.25 m · sin δ (below it), so the teeth are whole at the heel. Between the root
    /// and tip circles the heel is the back cone, trimmed by [`BevelGear::trims`].
    pub fn back_offset(&self) -> f64 {
        -1.25 * self.module * self.pitch_angle().sin()
    }

    /// Outside radius, at the heel: r + m · cos δ.
    pub fn outside_radius(&self) -> f64 {
        self.pitch_radius() + self.module * self.pitch_angle().cos()
    }

    /// Module at the toe: the teeth shrink towards the apex.
    pub fn toe_module(&self) -> f64 {
        self.module * (1.0 - self.face() / self.cone_distance())
    }

    /// Apex height above the heel's pitch circle.
    fn apex_height(&self) -> f64 {
        self.pitch_radius() / self.pitch_angle().tan()
    }

    /// Height of the toe's tip circle above the heel's pitch circle: where the sweep ends.
    fn end_height(&self) -> f64 {
        let d = self.pitch_angle();
        self.face() * d.cos() + self.toe_module() * d.sin()
    }

    /// Length of the sweep along the gear axis, from the back face to the toe's tip circle.
    pub fn axial_length(&self) -> f64 {
        self.end_height() - self.back_offset()
    }

    /// Axial distance from the back face to the cone apex.
    pub fn apex_distance(&self) -> f64 {
        self.apex_height() - self.back_offset()
    }

    /// Size of the sweep's end section relative to the back face's.
    pub fn toe_scale(&self) -> f64 {
        (self.apex_height() - self.end_height()) / self.apex_distance()
    }

    /// The pitch point half way along the face, in the gear's own frame: its radius and its
    /// axial position from the back face.
    pub fn mid_pitch_point(&self) -> (f64, f64) {
        let (d, f) = (self.pitch_angle(), self.face());
        (self.pitch_radius() - f / 2.0 * d.sin(), f / 2.0 * d.cos() - self.back_offset())
    }

    /// The two regions to cut away by revolving about the gear axis, in (radius, height above the
    /// back face): outside the back cone at the heel, and past the front cone at the toe (with
    /// the hub above the toe's root circle). Both cones are square to the pitch cone.
    pub fn trims(&self) -> [Vec<[f64; 2]>; 2] {
        let (d, m) = (self.pitch_angle(), self.module);
        let (sin, cos) = d.sin_cos();
        let z0 = self.back_offset();
        let r = self.pitch_radius();
        let reach = 4.0 * m;
        // Heel: the back cone runs from the heel's root circle (on the back face) outwards and
        // up past the tip; cut on the side away from the apex.
        let heel_root = [r - 1.25 * m * cos, 0.0];
        let heel_far = [heel_root[0] + reach * cos, heel_root[1] + reach * sin];
        let away = [sin, -cos];
        let heel = vec![heel_root, heel_far, [heel_far[0] + reach * away[0], heel_far[1] + reach * away[1]], [heel_root[0] + reach * away[0], heel_root[1] + reach * away[1]]];
        // Toe: the front cone through the toe's root circle; cut on the apex side, down to the axis.
        let (rt, zt, mt) = (r - self.face() * sin, self.face() * cos, self.toe_module());
        let toe_root = [rt - 1.25 * mt * cos, zt - 1.25 * mt * sin - z0];
        let toe_far = [toe_root[0] + reach * cos, toe_root[1] + reach * sin];
        let top = self.axial_length() + reach;
        let toe = vec![toe_root, toe_far, [toe_far[0], top], [0.0, top], [0.0, toe_root[1]]];
        [heel, toe]
    }

    /// Whether a point at `radius` and `height` above the back face is between the back cone and
    /// the front cone (the trims keep it).
    pub fn kept(&self, radius: f64, height: f64) -> bool {
        let (sin, cos) = self.pitch_angle().sin_cos();
        let [heel, toe] = self.trims();
        // Signed distance along the pitch cone from each cone: + towards the apex.
        let along = |from: [f64; 2], p: [f64; 2]| -(p[0] - from[0]) * sin + (p[1] - from[1]) * cos;
        let p = [radius, height];
        along(heel[0], p) >= 0.0 && (along(toe[0], p) <= 0.0 || height < toe[0][1])
    }

    /// The section of the teeth at the back face, tooth 0 on +X.
    ///
    /// Tredgold: the tooth is drawn on the back cone as the involute of a spur gear of radius
    /// r / cos δ. Every surface of a straight bevel tooth is a cone through the apex, so its
    /// section by the flat back face is that back-cone outline projected from the apex onto
    /// the face; a sweep from there towards the apex, shrinking, rebuilds the cones exactly.
    /// (Laying the outline into the plane instead, as before, thinned the teeth by cos² δ.)
    pub fn profile(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        let delta = self.pitch_angle();
        let (sin, cos) = delta.sin_cos();
        let r = self.pitch_radius();
        let rv = r / cos;
        let m = self.module;
        let (apex, back) = (self.apex_height(), self.back_offset());
        if self.end_height() >= apex {
            return Err(("teeth", "the gear is too flat for teeth this size: the face reaches the cone apex; use a smaller module or face width".into()));
        }
        let virt = Circles { pitch: rv, base: rv * self.pressure_angle.to_radians().cos(), tip: rv + m, root: rv - 1.25 * m };
        let half_pitch = (PI * m / 2.0 - self.backlash) / (2.0 * rv);
        let vflank = involute_flank(&virt, self.pressure_angle.to_radians(), half_pitch, self.flank_points as usize)?;
        let flank: Flank = vflank
            .iter()
            .map(|&(rho, psi)| {
                // On the back cone: d along it from the pitch circle, outward and up.
                let d = rho - rv;
                let (radius, height) = (r + d * cos, d * sin);
                // The arc along its circle is kept, so the angle about the axis is arc / radius.
                let angle = rho * psi / radius;
                // Projected from the apex onto the back face: the angle stays, the radius scales.
                (radius * (apex - back) / (apex - height), angle)
            })
            .collect();
        assemble(self.teeth, &flank, 0.0)
    }
}

/// A rigid placement in another part's frame: unit axes and origin, in that part's coordinates
/// (x and y in its sketch plane, z along the plane's normal).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub z: [f64; 3],
    pub origin: [f64; 3],
}

impl Frame {
    /// A part's point (x, y in its plane, z along its normal) in the other part's coordinates.
    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let mut out = self.origin;
        for (i, o) in out.iter_mut().enumerate() {
            *o += p[0] * self.x[i] + p[1] * self.y[i] + p[2] * self.z[i];
        }
        out
    }
}

/// Where the mate (pinion) of a bevel or hypoid pair goes, in the gear's frame (gear axis +z,
/// back face z = 0, tooth 0 on +x). Shafts cross at 90°: the pinion lies on the +x side with
/// its axis along x, pointing at the gear's axis, and its axis is moved `offset` along y (a
/// hypoid pair; 0 for bevel gears). It is slid along its axis until the two pitch cones' mid-face
/// points meet, and turned so a tooth space faces the gear's tooth there, allowing for each
/// member's twist (`gear_twist`, `pinion_twist`: radians from back face to toe).
pub fn bevel_pair_frame(gear: &BevelGear, pinion: &BevelGear, offset: f64, gear_twist: f64, pinion_twist: f64) -> Frame {
    let (rg, zg) = gear.mid_pitch_point();
    let (rp, zp) = pinion.mid_pitch_point();
    // The pinion's axis points at the gear's axis (−x); its azimuth 0 faces down (−z), towards
    // the contact line; y completes a right-handed frame.
    let z = [-1.0, 0.0, 0.0];
    let (x0, y0) = ([0.0, 0.0, -1.0], [0.0, -1.0, 0.0]);
    // Its mid-face pitch point (rp along x0, zp along z) on the gear's ((rg, 0, zg)).
    let origin = [rg + zp, offset, zg + rp];
    // Twist reached at each mid-face point: the sweep turns in proportion to the axial travel.
    let at = |b: &BevelGear, twist: f64, zm: f64| twist * zm / b.axial_length();
    let (tg, tp) = (at(gear, gear_twist, zg), at(pinion, pinion_twist, zp));
    // The gear's tooth sits at azimuth tg there, an arc tg · rg towards +y. The pinion's azimuth
    // runs towards −y at the contact, so its tooth space must sit at −tg · rg / rp; its teeth are
    // at turn + tp + 2πk/z, its spaces half a tooth on.
    let turn = -tg * rg / rp - tp - PI / f64::from(pinion.teeth);
    let (s, c) = turn.sin_cos();
    let x = [c * x0[0] + s * y0[0], c * x0[1] + s * y0[1], c * x0[2] + s * y0[2]];
    let y = [-s * x0[0] + c * y0[0], -s * x0[1] + c * y0[1], -s * x0[2] + c * y0[2]];
    Frame { x, y, z, origin }
}

/// A cylindrical worm with a straight-sided axial profile (ZA / Archimedean). Its section square
/// to the axis is a gear outline with one tooth per start, so a twisted sweep of that section
/// (one turn per lead) is the exact thread.
#[derive(Clone, Debug)]
pub struct Worm {
    pub starts: u32,
    /// Axial module.
    pub module: f64,
    /// Diameter factor q: pitch diameter = q × module.
    pub diameter_factor: f64,
    /// Axial pressure angle in degrees.
    pub pressure_angle: f64,
    pub backlash: f64,
    pub flank_points: u32,
}

impl Worm {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        if !(1..=6).contains(&self.starts) {
            return Err(("starts", "must be 1..=6".into()));
        }
        if !(self.module.is_finite() && self.module >= 0.1 && self.module <= 50.0) {
            return Err(("module", "must be 0.1..=50 mm".into()));
        }
        if !(self.diameter_factor.is_finite() && (5.0..=30.0).contains(&self.diameter_factor)) {
            return Err(("diameter_factor", "must be 5..=30".into()));
        }
        if !(self.pressure_angle.is_finite() && (10.0..=30.0).contains(&self.pressure_angle)) {
            return Err(("pressure_angle", "must be 10..=30 degrees".into()));
        }
        if !(self.backlash.is_finite() && self.backlash >= 0.0 && self.backlash < self.module / 2.0) {
            return Err(("backlash", "must be at least 0 and smaller than half the module".into()));
        }
        if !(2..=40).contains(&self.flank_points) {
            return Err(("flank_points", "must be 2..=40".into()));
        }
        Ok(())
    }

    pub fn circles(&self) -> Circles {
        let pitch = self.diameter_factor * self.module / 2.0;
        // No base circle: the axial flanks are straight. Report the pitch radius in its place.
        Circles { pitch, base: pitch, tip: pitch + self.module, root: pitch - 1.25 * self.module }
    }

    /// Axial distance the thread advances per turn.
    pub fn lead(&self) -> f64 {
        f64::from(self.starts) * PI * self.module
    }

    /// Lead angle γ at the pitch diameter, radians.
    pub fn lead_angle(&self) -> f64 {
        (f64::from(self.starts) / self.diameter_factor).atan()
    }

    /// Section square to the axis at the profile plane, thread 0 centred on +X, turned by
    /// `rotation` radians.
    pub fn section(&self, rotation: f64) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        let c = self.circles();
        let tan_a = self.pressure_angle.to_radians().tan();
        // Axial tooth thickness at radius r; its angular half-width is π·t / lead.
        let t = |r: f64| PI * self.module / 2.0 - self.backlash - 2.0 * (r - c.pitch) * tan_a;
        if t(c.tip) <= 0.0 || PI * self.module - t(c.root) <= 0.0 {
            return Err(("pressure_angle", "the thread comes to a point; use a smaller pressure angle".into()));
        }
        let lead = self.lead();
        let psi = |r: f64| PI * t(r) / lead;
        // The flank is a spiral; keep a point every 3 degrees of it.
        let sweep = (psi(c.root) - psi(c.tip)).to_degrees();
        let n = (self.flank_points as usize).max((sweep / 3.0).ceil() as usize + 1).min(120);
        let flank: Flank = (0..n)
            .map(|i| {
                let r = c.root + (c.tip - c.root) * i as f64 / (n - 1) as f64;
                (r, psi(r))
            })
            .collect();
        assemble(self.starts, &flank, rotation)
    }

    /// The matching wheel, as the helical gear that meshes with this worm on crossed axes:
    /// transverse module and pressure angle equal the worm's axial ones, helix angle equals the
    /// worm's lead angle, same hand. Not throated.
    pub fn wheel(&self, teeth: u32) -> SpurGear {
        let g = self.lead_angle();
        SpurGear {
            teeth,
            module: self.module * g.cos(),
            pressure_angle: (self.pressure_angle.to_radians().tan() * g.cos()).atan().to_degrees(),
            helix_angle: g.to_degrees(),
            backlash: self.backlash * g.cos(),
            flank_points: self.flank_points,
            mods: Mods::default(),
        }
    }
}

/// A hypoid gear pair for shafts at 90 degrees, offset by `offset` mm, sized by the usual
/// first-order rules, and built as spiral bevel members:
///
/// - offset angle ε in the pitch plane: sin ε = offset / gear pitch radius;
/// - pinion spiral angle = gear spiral angle + ε, opposite hands;
/// - both members share the normal module, so the pinion's heel module is
///   module · cos β2 / cos β1 (it grows with the offset);
/// - pitch cone angles as for a bevel pair with the same tooth counts.
///
/// Each member's teeth are a conical spiral: the heel profile (Tredgold, in the transverse
/// plane) swept towards the apex while it shrinks and twists, the twist chosen so the teeth
/// cross the mean cone at the spiral angle. This is not a generated hypoid flank.
#[derive(Clone, Debug)]
pub struct Hypoid {
    pub gear_teeth: u32,
    pub pinion_teeth: u32,
    /// The gear's heel transverse module.
    pub module: f64,
    /// Normal pressure angle, degrees.
    pub pressure_angle: f64,
    /// The gear's spiral angle, degrees.
    pub spiral_angle: f64,
    pub offset: f64,
    /// Normal backlash, mm.
    pub backlash: f64,
    pub flank_points: u32,
    /// Face width along the pitch cone, both members; 0 picks 0.3 × the gear's cone distance.
    pub face_width: f64,
}

/// One member of a hypoid pair, ready to build.
#[derive(Clone, Debug)]
pub struct HypoidMember {
    pub bevel: BevelGear,
    /// Spiral angle, radians.
    pub spiral: f64,
    /// Twist over the whole sweep (back face to the toe's tip circle) for a right-hand member,
    /// radians.
    pub twist: f64,
}

impl Hypoid {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        for (f, z) in [("gear_teeth", self.gear_teeth), ("pinion_teeth", self.pinion_teeth)] {
            if !(MIN_TEETH..=MAX_TEETH).contains(&z) {
                return Err((f, format!("must be {MIN_TEETH}..={MAX_TEETH}")));
            }
        }
        if self.pinion_teeth > self.gear_teeth {
            return Err(("pinion_teeth", "must not exceed gear_teeth".into()));
        }
        if !(self.spiral_angle.is_finite() && (0.0..=45.0).contains(&self.spiral_angle)) {
            return Err(("spiral_angle", "must be 0..=45 degrees".into()));
        }
        if !(self.module.is_finite() && self.module >= 0.1 && self.module <= 50.0) {
            return Err(("module", "must be 0.1..=50 mm".into()));
        }
        let r2 = self.module * f64::from(self.gear_teeth) / 2.0;
        if !(self.offset.is_finite() && self.offset >= 0.0 && self.offset <= 0.25 * 2.0 * r2) {
            return Err(("offset", format!("must be 0..={:.3} mm, a quarter of the gear's pitch diameter", 0.5 * r2)));
        }
        if self.pinion_spiral().to_degrees() > 55.0 {
            return Err(("offset", "makes the pinion's spiral angle over 55 degrees; use a smaller offset or spiral angle".into()));
        }
        Ok(())
    }

    /// Offset angle ε in the pitch plane, radians.
    pub fn offset_angle(&self) -> f64 {
        let r2 = self.module * f64::from(self.gear_teeth) / 2.0;
        (self.offset / r2).clamp(-1.0, 1.0).asin()
    }

    pub fn pinion_spiral(&self) -> f64 {
        self.spiral_angle.to_radians() + self.offset_angle()
    }

    fn member(&self, teeth: u32, mate: u32, spiral: f64, module: f64, face: f64) -> Result<HypoidMember, (&'static str, String)> {
        let alpha_t = (self.pressure_angle.to_radians().tan() / spiral.cos()).atan().to_degrees();
        let bevel = BevelGear {
            teeth,
            mate_teeth: mate,
            module,
            pressure_angle: alpha_t,
            backlash: self.backlash / spiral.cos(),
            flank_points: self.flank_points,
            face_width: face,
        };
        bevel.validate()?;
        let mean_radius = bevel.pitch_radius() * (1.0 - bevel.face() / (2.0 * bevel.cone_distance()));
        // Turn per axial length that puts the teeth at the spiral angle on the mean cone (over the
        // face, F·tanβ / r_mean in F·cos δ), carried over the whole sweep.
        let rate = bevel.face() * spiral.tan() / mean_radius / (bevel.face() * bevel.pitch_angle().cos());
        Ok(HypoidMember { twist: rate * bevel.axial_length(), spiral, bevel })
    }

    /// (gear, pinion).
    pub fn members(&self) -> Result<(HypoidMember, HypoidMember), (&'static str, String)> {
        self.validate()?;
        let b2 = self.spiral_angle.to_radians();
        let b1 = self.pinion_spiral();
        let m1 = self.module * b2.cos() / b1.cos();
        let probe = BevelGear {
            teeth: self.gear_teeth,
            mate_teeth: self.pinion_teeth,
            module: self.module,
            pressure_angle: 20.0,
            backlash: 0.0,
            flank_points: self.flank_points,
            face_width: 0.0,
        };
        let face = if self.face_width > 0.0 { self.face_width } else { 0.3 * probe.cone_distance() };
        let gear = self.member(self.gear_teeth, self.pinion_teeth, b2, self.module, face)?;
        let pinion = self.member(self.pinion_teeth, self.gear_teeth, b1, m1, face)?;
        Ok((gear, pinion))
    }
}

/// An internal (ring) gear: teeth point inwards from a rim. Its tooth spaces are shaped like the
/// teeth of an external gear, so the inner outline is built as one: "teeth" reaching out to the
/// ring's root (pitch + 1.25 m) and spaces in to its tips (pitch − m).
#[derive(Clone, Debug)]
pub struct InternalGear {
    pub teeth: u32,
    pub module: f64,
    pub pressure_angle: f64,
    pub backlash: f64,
    pub flank_points: u32,
    /// Rim thickness outside the tooth roots, mm.
    pub rim: f64,
}

impl InternalGear {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        if !(12..=300).contains(&self.teeth) {
            return Err(("teeth", "must be 12..=300".into()));
        }
        if !(self.module.is_finite() && self.module >= 0.1 && self.module <= 50.0) {
            return Err(("module", "must be 0.1..=50 mm".into()));
        }
        if !(self.pressure_angle.is_finite() && (14.5..=30.0).contains(&self.pressure_angle)) {
            return Err(("pressure_angle", "must be 14.5..=30 degrees".into()));
        }
        if !(self.backlash.is_finite() && self.backlash >= 0.0 && self.backlash < self.module / 2.0) {
            return Err(("backlash", "must be at least 0 and smaller than half the module".into()));
        }
        if !(2..=40).contains(&self.flank_points) {
            return Err(("flank_points", "must be 2..=40".into()));
        }
        if !(self.rim.is_finite() && self.rim > 0.0 && self.rim <= 10_000.0) {
            return Err(("rim", "must be more than 0 and at most 10000 mm".into()));
        }
        Ok(())
    }

    /// Pitch, base, tip (inner, pitch − m) and root (outer, pitch + 1.25 m) radii.
    pub fn circles(&self) -> Circles {
        let pitch = self.module * f64::from(self.teeth) / 2.0;
        Circles {
            pitch,
            base: pitch * self.pressure_angle.to_radians().cos(),
            tip: pitch - self.module,
            root: pitch + 1.25 * self.module,
        }
    }

    pub fn outer_radius(&self) -> f64 {
        self.circles().root + self.rim
    }

    /// The inner (toothed) outline, counter-clockwise, with a tooth centred at angle `rotation`.
    pub fn profile(&self, rotation: f64) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        let c = self.circles();
        // The spaces, as teeth of an external gear: out to the ring's root, in to its tips.
        let spaces = Circles { pitch: c.pitch, base: c.base, tip: c.root, root: c.tip };
        let half_space = (PI * self.module / 2.0 + self.backlash) / (2.0 * c.pitch);
        let flank = involute_flank(&spaces, self.pressure_angle.to_radians(), half_space, self.flank_points as usize)
            .map_err(|_| ("teeth", "the tooth spaces close at the root; use a smaller pressure angle".to_string()))?;
        assemble(self.teeth, &flank, rotation + PI / f64::from(self.teeth))
            .map_err(|(_, r)| ("teeth", format!("the ring's teeth do not fit: {r}")))
    }

    /// Fewest teeth difference to a spur pinion that avoids tip interference, the usual rule of
    /// thumb for full-depth teeth (12 at 20°, more at smaller pressure angles).
    pub fn min_difference(&self) -> u32 {
        if self.pressure_angle >= 20.0 { 12 } else { 15 }
    }
}

/// A planetary (epicyclic) set: a sun, `planets` equal planets on a carrier and an internal ring,
/// all with the same module and pressure angle. Ring teeth = sun + 2 × planet.
#[derive(Clone, Debug)]
pub struct Planetary {
    pub sun_teeth: u32,
    pub planet_teeth: u32,
    pub planets: u32,
    pub module: f64,
    pub pressure_angle: f64,
    pub backlash: f64,
    pub flank_points: u32,
    pub rim: f64,
    /// Root fillet and tip relief for the sun and planets. Profile shift must stay 0: the
    /// planets' placement assumes standard centre distances.
    pub mods: Mods,
}

/// A part's outline, placed: points in the sketch plane and its centre.
pub type Placed = (Vec<[f64; 2]>, [f64; 2]);

/// Where a part built about its own origin (tooth 0 on +x) goes: its centre in the sketch plane
/// and its turn about the plane's normal, radians, counter-clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub centre: [f64; 2],
    pub turn: f64,
}

impl Placement {
    pub const ORIGIN: Placement = Placement { centre: [0.0, 0.0], turn: 0.0 };

    /// `pts` turned and moved into place.
    pub fn apply(&self, pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
        place(pts.to_vec(), self.turn, self.centre).0
    }
}

fn place(pts: Vec<[f64; 2]>, rot: f64, centre: [f64; 2]) -> Placed {
    let (sin, cos) = rot.sin_cos();
    (pts.iter().map(|p| [p[0] * cos - p[1] * sin + centre[0], p[0] * sin + p[1] * cos + centre[1]]).collect(), centre)
}

impl Planetary {
    pub fn ring_teeth(&self) -> u32 {
        self.sun_teeth + 2 * self.planet_teeth
    }

    fn spur(&self, teeth: u32) -> SpurGear {
        SpurGear {
            teeth,
            module: self.module,
            pressure_angle: self.pressure_angle,
            helix_angle: 0.0,
            backlash: self.backlash,
            flank_points: self.flank_points,
            mods: self.mods.clone(),
        }
    }

    pub fn ring(&self) -> InternalGear {
        InternalGear {
            teeth: self.ring_teeth(),
            module: self.module,
            pressure_angle: self.pressure_angle,
            backlash: self.backlash,
            flank_points: self.flank_points,
            rim: self.rim,
        }
    }

    /// Distance from the sun's centre to each planet's.
    pub fn carrier_radius(&self) -> f64 {
        self.module * f64::from(self.sun_teeth + self.planet_teeth) / 2.0
    }

    /// Speed ratio with the ring held, the sun driving and the carrier as output.
    pub fn ratio(&self) -> f64 {
        1.0 + f64::from(self.ring_teeth()) / f64::from(self.sun_teeth)
    }

    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        self.spur(self.sun_teeth).validate().map_err(|(_, r)| ("sun_teeth", r))?;
        self.spur(self.planet_teeth).validate().map_err(|(_, r)| ("planet_teeth", r))?;
        self.ring().validate().map_err(|(f, r)| if f == "teeth" { ("planet_teeth", format!("ring: {r}")) } else { (f, r) })?;
        if !(2..=12).contains(&self.planets) {
            return Err(("planets", "must be 2..=12".into()));
        }
        if self.mods.shift != 0.0 {
            return Err(("profile_shift", "must be 0 in a planetary set".into()));
        }
        if (self.sun_teeth + self.ring_teeth()) % self.planets != 0 {
            return Err((
                "planets",
                format!(
                    "{} planets cannot be spaced evenly: sun + ring teeth ({}) must divide by the number of planets",
                    self.planets,
                    self.sun_teeth + self.ring_teeth()
                ),
            ));
        }
        // Neighbouring planets' tip circles must not touch.
        let gap = 2.0 * self.carrier_radius() * (PI / f64::from(self.planets)).sin();
        let tip = 2.0 * self.spur(self.planet_teeth).circles().tip;
        if gap <= tip + 0.5 * self.module {
            return Err(("planets", format!("{} planets of {} teeth collide; use fewer or smaller planets", self.planets, self.planet_teeth)));
        }
        Ok(())
    }

    /// Each planet's placement (the first on +x) and the ring's turn. The sun sits at the origin
    /// unturned, with a tooth on +x.
    pub fn placements(&self) -> Result<(Vec<Placement>, f64), (&'static str, String)> {
        self.validate()?;
        let (zs, zp, zr) = (f64::from(self.sun_teeth), f64::from(self.planet_teeth), f64::from(self.ring_teeth()));
        let a = self.carrier_radius();
        let mut planets = Vec::new();
        let mut ring_rot = 0.0;
        for i in 0..self.planets {
            let th = 2.0 * PI * f64::from(i) / f64::from(self.planets);
            // The sun's tooth phase where it meets this planet (whole numbers: a tooth centred).
            let f = th * zs / (2.0 * PI);
            // The planet faces the sun (direction th + π) with the mirrored phase, half a tooth on:
            // a gap where the sun has a tooth.
            let psi = th + PI - PI * (1.0 - 2.0 * f) / zp;
            planets.push(Placement { centre: [a * th.cos(), a * th.sin()], turn: psi });
            if i == 0 {
                // The ring meets planet 0 on the far side (direction th) with the same phase
                // sense, half a tooth on. Even spacing makes this hold for every planet.
                let g = (th - psi) * zp / (2.0 * PI);
                ring_rot = th - (g + 0.5) * 2.0 * PI / zr;
            }
        }
        Ok((planets, ring_rot))
    }

    /// The planet outline about its own origin, tooth 0 on +x.
    pub fn planet_profile(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.spur(self.planet_teeth).profile()
    }

    /// The sun outline, at the origin.
    pub fn sun_profile(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.spur(self.sun_teeth).profile()
    }

    /// Pitch radii of the sun and of each planet.
    pub fn pitch_radii(&self) -> (f64, f64) {
        (self.spur(self.sun_teeth).circles().pitch, self.spur(self.planet_teeth).circles().pitch)
    }

    /// (sun, planets, ring) outlines in place. The sun has a tooth on +x and planet 0 sits on +x.
    pub fn layout(&self) -> Result<(Placed, Vec<Placed>, Placed), (&'static str, String)> {
        let (placements, ring_rot) = self.placements()?;
        let sun = (self.sun_profile()?, [0.0, 0.0]);
        let planet = self.planet_profile()?;
        let planets = placements.iter().map(|p| (p.apply(&planet), p.centre)).collect();
        let ring = (self.ring().profile(ring_rot)?, [0.0, 0.0]);
        Ok((sun, planets, ring))
    }
}

/// A cycloidal-tooth gear, as in clocks. Above the pitch circle each flank is an epicycloid
/// traced by a circle of half the mating gear's pitch radius rolling on this gear's pitch
/// circle; below it the flank is radial (the hypocycloid of a circle of half this gear's own
/// pitch radius is a straight line). Its mate is built the same way with the roles swapped.
#[derive(Clone, Debug)]
pub struct CycloidalGear {
    pub teeth: u32,
    pub mate_teeth: u32,
    pub module: f64,
    pub backlash: f64,
    pub flank_points: u32,
}

impl CycloidalGear {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        for (f, z) in [("teeth", self.teeth), ("mate_teeth", self.mate_teeth)] {
            if !(MIN_TEETH..=300).contains(&z) {
                return Err((f, format!("must be {MIN_TEETH}..=300")));
            }
        }
        if !(self.module.is_finite() && self.module >= 0.1 && self.module <= 50.0) {
            return Err(("module", "must be 0.1..=50 mm".into()));
        }
        if !(self.backlash.is_finite() && self.backlash >= 0.0 && self.backlash < self.module / 2.0) {
            return Err(("backlash", "must be at least 0 and smaller than half the module".into()));
        }
        if !(2..=40).contains(&self.flank_points) {
            return Err(("flank_points", "must be 2..=40".into()));
        }
        Ok(())
    }

    pub fn pitch_radius(&self) -> f64 {
        self.module * f64::from(self.teeth) / 2.0
    }

    pub fn root_radius(&self) -> f64 {
        self.pitch_radius() - 1.25 * self.module
    }

    pub fn mate(&self) -> CycloidalGear {
        CycloidalGear { teeth: self.mate_teeth, mate_teeth: self.teeth, ..self.clone() }
    }

    /// One flank, root to tip, and the tip radius reached (r + m, or less where the flanks meet).
    fn flank(&self) -> (Flank, f64) {
        let r = self.pitch_radius();
        let b = self.module * f64::from(self.mate_teeth) / 4.0; // half the mate's pitch radius
        let psi_p = (PI * self.module / 2.0 - self.backlash) / (2.0 * r);
        // Point of the epicycloid after the rolling circle has turned through φ about the gear.
        let epi = |phi: f64| {
            let k = (r + b) / b;
            let (x, y) = ((r + b) * phi.cos() - b * (k * phi).cos(), (r + b) * phi.sin() - b * (k * phi).sin());
            (x.hypot(y), psi_p - y.atan2(x))
        };
        // Find φ where the flank reaches r + m, or where it would cross the tooth's centre line.
        let (mut lo, mut hi) = (0.0, PI / 2.0);
        for _ in 0..100 {
            let mid = (lo + hi) / 2.0;
            let (rr, psi) = epi(mid);
            if rr < r + self.module && psi > 0.02 * psi_p {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let n = self.flank_points as usize;
        let mut flank = vec![(self.root_radius(), psi_p)];
        // Points closer together near the tip, where the epicycloid curves most.
        flank.extend((0..n).map(|i| {
            let t = i as f64 / (n - 1) as f64;
            epi(lo * (1.0 - (1.0 - t) * (1.0 - t)))
        }));
        let tip = flank.last().map_or(r, |f| f.0);
        (flank, tip)
    }

    pub fn tip_radius(&self) -> f64 {
        self.flank().1
    }

    pub fn profile(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        assemble(self.teeth, &self.flank().0, 0.0)
    }

    /// (this gear at the origin, its mate in mesh on +x). Cycloidal gears run correctly only at
    /// exactly this centre distance.
    pub fn pair(&self) -> Result<(Placed, Placed), (&'static str, String)> {
        let m = self.mate_placement();
        Ok(((self.profile()?, [0.0, 0.0]), (m.apply(&self.mate().profile()?), m.centre)))
    }

    /// Where the mate goes: on +x at the centre distance, turned so a gap faces this gear's
    /// tooth on +x.
    pub fn mate_placement(&self) -> Placement {
        let a = self.pitch_radius() + self.mate().pitch_radius();
        Placement { centre: [a, 0.0], turn: PI - PI / f64::from(self.mate_teeth) }
    }
}

/// A cycloidal drive: a lobed disc (one lobe fewer than pins) rolling on an eccentric inside a
/// ring of pins. The housing here carries the pins as half-round bumps on its bore.
#[derive(Clone, Debug)]
pub struct CycloidalDrive {
    pub pins: u32,
    /// Radius of the circle through the pin centres.
    pub pin_circle: f64,
    pub pin_radius: f64,
    pub eccentricity: f64,
    /// Points per disc lobe.
    pub lobe_points: u32,
}

impl CycloidalDrive {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        if !(4..=60).contains(&self.pins) {
            return Err(("pins", "must be 4..=60".into()));
        }
        if !(self.pin_circle.is_finite() && self.pin_circle >= 5.0 && self.pin_circle <= 5000.0) {
            return Err(("pin_circle_diameter", "must be 10..=10000 mm".into()));
        }
        let gap = 2.0 * self.pin_circle * (PI / f64::from(self.pins)).sin();
        if !(self.pin_radius.is_finite() && self.pin_radius > 0.0 && 2.0 * self.pin_radius < 0.8 * gap) {
            return Err(("pin_diameter", format!("must be more than 0 and less than {:.3} mm, so the pins do not touch", 0.8 * gap)));
        }
        let e_max = self.pin_circle / f64::from(self.pins);
        if !(self.eccentricity.is_finite() && self.eccentricity > 0.0 && self.eccentricity < e_max) {
            return Err(("eccentricity", format!("must be more than 0 and less than {e_max:.3} mm (pin circle radius / pins)")));
        }
        if !(8..=200).contains(&self.lobe_points) {
            return Err(("lobe_points", "must be 8..=200".into()));
        }
        Ok(())
    }

    pub fn ratio(&self) -> f64 {
        f64::from(self.pins - 1)
    }

    /// The disc's outline about its own centre, which sits at (eccentricity, 0) when placed.
    pub fn disc(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        let (n, r, rr, e) = (f64::from(self.pins), self.pin_circle, self.pin_radius, self.eccentricity);
        let count = (self.pins - 1) * self.lobe_points;
        let mut pts: Vec<[f64; 2]> = (0..count)
            .map(|i| {
                let t = 2.0 * PI * f64::from(i) / f64::from(count);
                let psi = ((1.0 - n) * t).sin().atan2(r / (e * n) - ((1.0 - n) * t).cos());
                [r * t.cos() - rr * (t + psi).cos() - e * (n * t).cos(), -r * t.sin() + rr * (t + psi).sin() + e * (n * t).sin()]
            })
            .collect();
        // The formula runs clockwise; keep outlines counter-clockwise.
        pts.reverse();
        // A pin too large for the lobes' curvature folds the outline over itself: refuse it.
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let d = (b[1].atan2(b[0]) - a[1].atan2(a[0]) + PI).rem_euclid(2.0 * PI) - PI;
            if d <= 0.0 {
                return Err(("pin_diameter", "the disc outline folds over itself; use smaller pins or less eccentricity".into()));
            }
        }
        Ok(pts)
    }

    /// The housing's bore: the pin circle with each pin's inner half standing in from it.
    pub fn housing_bore(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        let (n, r, rr) = (self.pins, self.pin_circle, self.pin_radius);
        let step = 2.0 * PI / f64::from(n);
        // Where a pin's circle crosses the pin circle: γ about the pin's centre from the inward
        // direction, δ about the drive's centre from the pin.
        let gamma = (rr / (2.0 * r)).acos();
        let delta = (rr * gamma.sin() / r).asin();
        let arc_pts = self.lobe_points as usize;
        let mut out = Vec::new();
        for k in 0..n {
            let th = step * f64::from(k);
            let (cx, cy) = (r * th.cos(), r * th.sin());
            // The pin's inner arc, from the crossing at th − δ round to the one at th + δ.
            for j in 0..=arc_pts {
                let u = th + PI + gamma - 2.0 * gamma * j as f64 / arc_pts as f64;
                out.push([cx + rr * u.cos(), cy + rr * u.sin()]);
            }
            // Along the pin circle to the next pin.
            let (a0, a1) = (th + delta, th + step - delta);
            for j in 1..arc_pts {
                let a = a0 + (a1 - a0) * j as f64 / arc_pts as f64;
                out.push([r * a.cos(), r * a.sin()]);
            }
        }
        Ok(out)
    }
}

/// A straight-toothed rack for a spur pinion. The pitch line lies on y = 0 and the teeth point
/// up (+y), the first starting at x = 0; the bar's back is `back` mm below the root.
#[derive(Clone, Debug)]
pub struct Rack {
    pub teeth: u32,
    pub module: f64,
    pub pressure_angle: f64,
    pub backlash: f64,
    /// Material below the root line, mm.
    pub back: f64,
}

pub const MAX_RACK_TEETH: u32 = 500;

impl Rack {
    pub fn validate(&self) -> Result<(), (&'static str, String)> {
        if !(1..=MAX_RACK_TEETH).contains(&self.teeth) {
            return Err(("teeth", format!("must be 1..={MAX_RACK_TEETH}")));
        }
        if !(self.module.is_finite() && self.module >= 0.1 && self.module <= 50.0) {
            return Err(("module", "must be 0.1..=50 mm".into()));
        }
        if !(self.pressure_angle.is_finite() && (10.0..=30.0).contains(&self.pressure_angle)) {
            return Err(("pressure_angle", "must be 10..=30 degrees".into()));
        }
        if !(self.backlash.is_finite() && self.backlash >= 0.0 && self.backlash < self.module / 2.0) {
            return Err(("backlash", "must be at least 0 and smaller than half the module".into()));
        }
        if !(self.back.is_finite() && self.back > 0.0 && self.back <= 10_000.0) {
            return Err(("back", "must be more than 0 and at most 10000 mm".into()));
        }
        Ok(())
    }

    pub fn pitch(&self) -> f64 {
        PI * self.module
    }

    pub fn length(&self) -> f64 {
        self.pitch() * f64::from(self.teeth)
    }

    /// x of tooth `i`'s centre line.
    pub fn tooth_centre(&self, i: u32) -> f64 {
        (f64::from(i) + 0.5) * self.pitch()
    }

    /// Closed outline, counter-clockwise, last point not repeated. Exact: rack flanks are
    /// straight lines at the pressure angle.
    pub fn profile(&self) -> Result<Vec<[f64; 2]>, (&'static str, String)> {
        self.validate()?;
        let m = self.module;
        let tan_a = self.pressure_angle.to_radians().tan();
        // Half the tooth thickness at height y above the pitch line.
        let half = |y: f64| (PI * m / 2.0 - self.backlash) / 2.0 - y * tan_a;
        let (tip, root) = (m, -1.25 * m);
        let (s_tip, s_root) = (half(tip), half(root));
        if s_tip <= 0.0 || 2.0 * s_root >= self.pitch() {
            return Err(("pressure_angle", "the teeth come to a point or close the gaps; use a smaller pressure angle".into()));
        }
        let bottom = root - self.back;
        let mut out = vec![[self.length(), bottom], [self.length(), root]];
        // Along the top from right to left keeps the outline counter-clockwise.
        for i in (0..self.teeth).rev() {
            let x = self.tooth_centre(i);
            out.extend([[x + s_root, root], [x + s_tip, tip], [x - s_tip, tip], [x - s_root, root]]);
        }
        out.extend([[0.0, root], [0.0, bottom]]);
        Ok(out)
    }

    /// The spur pinion that meshes with this rack.
    pub fn pinion(&self, teeth: u32, flank_points: u32) -> SpurGear {
        self.pinion_with(teeth, flank_points, Mods::default())
    }

    /// The pinion with profile modifications. A shifted pinion sits x × module further from the
    /// rack's pitch line (see `pinion_in_mesh`).
    pub fn pinion_with(&self, teeth: u32, flank_points: u32, mods: Mods) -> SpurGear {
        SpurGear {
            teeth,
            module: self.module,
            pressure_angle: self.pressure_angle,
            helix_angle: 0.0,
            backlash: self.backlash,
            flank_points,
            mods,
        }
    }

    /// `pinion`'s profile placed in mesh over rack tooth `i`: centre on (tooth centre, pitch
    /// radius), turned so a tooth gap straddles that rack tooth. Returns (points, centre).
    pub fn pinion_in_mesh(&self, pinion: &SpurGear, i: u32) -> Result<(Vec<[f64; 2]>, [f64; 2]), (&'static str, String)> {
        let p = self.pinion_placement(pinion, i);
        Ok((p.apply(&pinion.profile()?), p.centre))
    }

    /// Where `pinion` goes to mesh over rack tooth `i`.
    pub fn pinion_placement(&self, pinion: &SpurGear, i: u32) -> Placement {
        // A shifted pinion's reference circle sits x × module above the pitch line.
        let centre = [self.tooth_centre(i), pinion.circles().pitch + pinion.mods.shift * pinion.module];
        // The profile's tooth 0 is on +x, so a gap is centred at π/z; turn it to point down.
        Placement { centre, turn: -PI / 2.0 - PI / f64::from(pinion.teeth) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(teeth: u32) -> SpurGear {
        SpurGear { teeth, module: 2.0, pressure_angle: 20.0, helix_angle: 0.0, backlash: 0.0, flank_points: 8, mods: Mods::default() }
    }

    fn polar(p: [f64; 2]) -> (f64, f64) {
        (p[0].hypot(p[1]), p[1].atan2(p[0]).rem_euclid(2.0 * PI))
    }

    #[test]
    fn circles_match_standard_formulas() {
        let c = gear(20).circles();
        assert!((c.pitch - 20.0).abs() < 1e-12);
        assert!((c.tip - 22.0).abs() < 1e-12);
        assert!((c.root - 17.5).abs() < 1e-12);
        assert!((c.base - 20.0 * 20f64.to_radians().cos()).abs() < 1e-12);
    }

    #[test]
    fn profile_stays_between_root_and_tip_and_is_ccw_monotonic() {
        for z in [6, 12, 17, 20, 41, 42, 60, 150] {
            let g = gear(z);
            let c = g.circles();
            let pts = g.profile().unwrap();
            let mut last = -1.0;
            for (i, &p) in pts.iter().enumerate() {
                let (r, a) = polar(p);
                assert!(r >= c.root - 1e-9 && r <= c.tip + 1e-9, "z={z} point {i} r={r}");
                // Tooth 0's first flank points sit just below angle 0 (wrap to ~2π).
                let a = if i < 12 && a > PI { a - 2.0 * PI } else { a };
                assert!(a >= last - 1e-12, "z={z} angle went backwards at {i}");
                last = a;
            }
        }
    }

    #[test]
    fn tooth_thickness_at_pitch_is_half_the_circular_pitch() {
        let g = SpurGear { flank_points: 40, ..gear(24) };
        let c = g.circles();
        let alpha = g.pressure_angle.to_radians();
        let psi_base = PI / (2.0 * 24.0) + inv(alpha);
        let psi_pitch = psi_base - inv((c.base / c.pitch).acos());
        let arc = 2.0 * psi_pitch * c.pitch;
        assert!((arc - PI * g.module / 2.0).abs() < 1e-9);
    }

    #[test]
    fn backlash_thins_teeth() {
        let a = gear(20).profile().unwrap();
        let b = SpurGear { backlash: 0.1, ..gear(20) }.profile().unwrap();
        // Tip land is narrower with backlash.
        let width = |pts: &[[f64; 2]]| {
            let tip = gear(20).circles().tip;
            let t: Vec<f64> = pts.iter().map(|&p| polar(p)).filter(|(r, a)| (r - tip).abs() < 1e-9 && *a < 0.5).map(|(_, a)| a).collect();
            t.iter().cloned().fold(f64::MIN, f64::max) - t.iter().cloned().fold(f64::MAX, f64::min)
        };
        assert!(width(&b) < width(&a));
    }

    #[test]
    fn hostile_inputs_are_refused_not_panicking() {
        for g in [
            SpurGear { teeth: 0, ..gear(20) },
            SpurGear { teeth: 10_000, ..gear(20) },
            SpurGear { module: f64::NAN, ..gear(20) },
            SpurGear { module: -1.0, ..gear(20) },
            SpurGear { pressure_angle: 90.0, ..gear(20) },
            SpurGear { backlash: 5.0, ..gear(20) },
            SpurGear { flank_points: 0, ..gear(20) },
            SpurGear { helix_angle: 60.0, ..gear(20) },
            SpurGear { helix_angle: f64::NAN, ..gear(20) },
        ] {
            assert!(g.profile().is_err(), "{g:?}");
        }
    }

    #[test]
    fn helical_uses_transverse_module_and_normal_tooth_height() {
        let g = SpurGear { helix_angle: 30.0, ..gear(20) };
        let c = g.circles();
        let mt = 2.0 / 30f64.to_radians().cos();
        assert!((c.pitch - mt * 10.0).abs() < 1e-12);
        assert!((c.tip - c.pitch - 2.0).abs() < 1e-12, "addendum is one normal module");
        assert!((c.pitch - c.root - 2.5).abs() < 1e-12, "dedendum is 1.25 normal modules");
        let at = (20f64.to_radians().tan() / 30f64.to_radians().cos()).atan();
        assert!((c.base - c.pitch * at.cos()).abs() < 1e-12);
        // Transverse tooth thickness at the pitch circle is half the transverse circular pitch.
        let psi_base = PI / 40.0 + inv(at);
        let arc = 2.0 * (psi_base - inv((c.base / c.pitch).acos())) * c.pitch;
        assert!((arc - PI * mt / 2.0).abs() < 1e-9);
        // Twist over the face width: b·tanβ / r.
        assert!((g.twist(10.0) - 10.0 * 30f64.to_radians().tan() / c.pitch).abs() < 1e-12);
        assert!(g.profile().is_ok());
    }

    #[test]
    fn zero_helix_is_the_spur_gear() {
        assert_eq!(gear(20).profile().unwrap(), SpurGear { helix_angle: 0.0, ..gear(20) }.profile().unwrap());
        assert_eq!(gear(20).twist(10.0), 0.0);
        assert!(SpurGear { helix_angle: 30.0, ..gear(10) }.min_teeth_without_undercut() < gear(10).min_teeth_without_undercut());
    }

    fn bevel(z: u32, mate: u32) -> BevelGear {
        BevelGear { teeth: z, mate_teeth: mate, module: 2.0, pressure_angle: 20.0, backlash: 0.0, flank_points: 8, face_width: 0.0 }
    }

    fn simple_ccw(pts: &[[f64; 2]], lo: f64, hi: f64) {
        // Star-shaped about the origin: radii within [lo, hi], angle never runs backwards, and
        // the angles add up to one full turn.
        let mut turned = 0.0;
        for (i, w) in pts.windows(2).enumerate() {
            let (r, _) = polar(w[1]);
            assert!(r >= lo - 1e-9 && r <= hi + 1e-9, "point {} r={r}", i + 1);
            let (a0, a1) = (w[0][1].atan2(w[0][0]), w[1][1].atan2(w[1][0]));
            let d = (a1 - a0 + PI).rem_euclid(2.0 * PI) - PI;
            assert!(d >= -1e-12, "angle went backwards at {}", i + 1);
            turned += d;
        }
        let (l, f) = (pts[pts.len() - 1], pts[0]);
        turned += (f[1].atan2(f[0]) - l[1].atan2(l[0]) + PI).rem_euclid(2.0 * PI) - PI;
        assert!((turned - 2.0 * PI).abs() < 1e-9, "turned {turned}");
    }

    #[test]
    fn bevel_cone_matches_standard_formulas() {
        let b = bevel(20, 40);
        let d = 0.5f64.atan();
        assert!((b.pitch_angle() - d).abs() < 1e-12);
        assert!((b.cone_distance() - 20.0 / d.sin()).abs() < 1e-12);
        assert!((b.face() - b.cone_distance() / 3.0).abs() < 1e-12);
        // The back face sits at the heel's root circle: 1.25 m·sin δ below the pitch circle, so
        // the apex is r / tan δ + 1.25 m·sin δ from it, and the sweep shrinks to (apex − L) / apex.
        assert!((b.back_offset() + 2.5 * d.sin()).abs() < 1e-12);
        assert!((b.apex_distance() - (20.0 / d.tan() + 2.5 * d.sin())).abs() < 1e-12);
        assert!((b.apex_distance() * (1.0 - b.toe_scale()) - b.axial_length()).abs() < 1e-9);
        // The section's tips reach past the outside radius r + m·cos δ (the back cone trims them
        // to it): projected from the apex down to the back face.
        let pts = b.profile().unwrap();
        let rmax = pts.iter().map(|&p| polar(p).0).fold(0.0, f64::max);
        let apex = 20.0 / d.tan();
        assert!((b.outside_radius() - (20.0 + 2.0 * d.cos())).abs() < 1e-12);
        assert!((rmax - b.outside_radius() * (apex + 2.5 * d.sin()) / (apex - 2.0 * d.sin())).abs() < 1e-9);
        // The trims keep the heel's tip and pitch points and cut past the back cone.
        let tip_h = 2.0 * d.sin() + 2.5 * d.sin();
        assert!(b.kept(b.outside_radius() - 1e-6, tip_h) && !b.kept(b.outside_radius() + 0.5, tip_h));
        assert!(b.kept(20.0, 2.5 * d.sin()) && !b.kept(20.0 + 1.0, 2.5 * d.sin() - 1.0));
        // A miter gear (1:1) sits at 45 degrees.
        assert!((bevel(25, 25).pitch_angle() - PI / 4.0).abs() < 1e-12);
        for (z, mate) in [(25, 25), (12, 60), (60, 12), (20, 40), (37, 11)] {
            simple_ccw(&bevel(z, mate).profile().unwrap(), 0.0, 100.0);
        }
    }

    #[test]
    fn bevel_teeth_keep_their_whole_depth_at_any_pitch_angle() {
        // Each section point lies on a line from the apex to the back-cone tooth outline. Follow
        // the tip and the root back to the back cone: they must sit m above and 1.25 m below the
        // pitch circle, a whole depth of 2.25 m (laid into the plane as before, it was
        // 2.25 m · cos² δ: a 73° ring gear's teeth came out a twelfth as deep).
        for (z, mate) in [(20, 20), (20, 40), (40, 20), (37, 11), (60, 12), (11, 60)] {
            let b = bevel(z, mate);
            let (delta, r, m) = (b.pitch_angle(), b.pitch_radius(), b.module);
            let apex = r / delta.tan(); // above the heel's pitch circle
            let back = b.back_offset();
            let pts = b.profile().unwrap();
            let radii: Vec<f64> = pts.iter().map(|&p| polar(p).0).collect();
            // Along the back cone from the pitch circle: d where the apex's line through the
            // section point (radius ρ at height `back`) meets it.
            let along = |rho: f64| {
                // Line: apex + t·((ρ, back) − (0, apex)); back cone: (r + d cos δ, d sin δ).
                // Solve for d: (r + d cos δ) / ρ = (apex − d sin δ) / (apex − back).
                (rho * apex - r * (apex - back)) / (rho * delta.sin() + (apex - back) * delta.cos())
            };
            let tip = along(radii.iter().cloned().fold(0.0, f64::max));
            let root = along(radii.iter().cloned().fold(f64::MAX, f64::min));
            assert!((tip - m).abs() < 1e-9, "{z}:{mate} tip {tip}");
            assert!((root + 1.25 * m).abs() < 1e-9, "{z}:{mate} root {root}");
        }
        // The face never reaches the apex within the input limits: with the automatic face (a third
        // of the cone distance) that needs z·cos δ ≤ 3·sin² δ, about mate teeth ≤ 3, and with the
        // widest face (half) mate teeth ≤ 4, both below the 6-tooth minimum. The flattest pair
        // still leaves room between the toe and the apex.
        let flattest = BevelGear { face_width: bevel(150, 6).cone_distance() / 2.0, ..bevel(150, 6) };
        assert!(flattest.toe_scale() > 0.0 && flattest.profile().is_ok());
    }

    #[test]
    fn bevel_refuses_too_wide_a_face() {
        let b = BevelGear { face_width: 1000.0, ..bevel(20, 20) };
        assert_eq!(b.profile().unwrap_err().0, "face_width");
        assert_eq!(BevelGear { mate_teeth: 2, ..bevel(20, 20) }.profile().unwrap_err().0, "mate_teeth");
    }

    fn worm(starts: u32) -> Worm {
        Worm { starts, module: 2.0, diameter_factor: 10.0, pressure_angle: 20.0, backlash: 0.0, flank_points: 8 }
    }

    #[test]
    fn worm_section_is_the_thread_cut_square_to_the_axis() {
        for starts in 1..=4 {
            let w = worm(starts);
            let c = w.circles();
            let pts = w.section(0.0).unwrap();
            simple_ccw(&pts, c.root, c.tip);
            // At the pitch radius the thread fills exactly half of each start's turn.
            let lead = w.lead();
            assert!((lead - f64::from(starts) * PI * 2.0).abs() < 1e-12);
            let psi_p = PI * (PI * 2.0 / 2.0) / lead;
            assert!((2.0 * psi_p - PI / f64::from(starts)).abs() < 1e-12);
        }
        assert!((worm(1).lead_angle() - 0.1f64.atan()).abs() < 1e-12);
        // Turning the section turns every point.
        let (a, b) = (worm(2).section(0.0).unwrap(), worm(2).section(0.3).unwrap());
        assert!((polar(b[0]).1 - polar(a[0]).1 - 0.3).rem_euclid(2.0 * PI) < 1e-9);
    }

    #[test]
    fn worm_wheel_matches_the_worm_pitch() {
        let w = worm(2);
        let wheel = w.wheel(30);
        // Transverse module and pressure angle of the wheel are the worm's axial ones.
        assert!((wheel.transverse_module() - 2.0).abs() < 1e-12);
        assert!((wheel.transverse_pressure_angle().to_degrees() - 20.0).abs() < 1e-9);
        assert!((wheel.helix_angle - w.lead_angle().to_degrees()).abs() < 1e-12);
        assert!(wheel.profile().is_ok());
    }

    #[test]
    fn worm_refuses_hostile_input() {
        for w in [
            Worm { starts: 0, ..worm(1) },
            Worm { starts: 99, ..worm(1) },
            Worm { diameter_factor: 1.0, ..worm(1) },
            Worm { module: f64::INFINITY, ..worm(1) },
            Worm { pressure_angle: 45.0, ..worm(1) },
            Worm { backlash: 5.0, ..worm(1) },
        ] {
            assert!(w.section(0.0).is_err(), "{w:?}");
        }
    }

    fn rack(teeth: u32) -> Rack {
        Rack { teeth, module: 2.0, pressure_angle: 20.0, backlash: 0.0, back: 5.0 }
    }

    #[test]
    fn rack_teeth_have_the_standard_shape() {
        let r = rack(10);
        let pts = r.profile().unwrap();
        assert_eq!(pts.len(), 4 + 4 * 10);
        // Signed area > 0: counter-clockwise.
        let area: f64 = (0..pts.len()).map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            a[0] * b[1] - b[0] * a[1]
        }).sum::<f64>() / 2.0;
        assert!(area > 0.0);
        // Bar (length × back, below the root line) plus 10 trapezoid teeth of height 2.25 m.
        let tan_a = 20f64.to_radians().tan();
        let (s_tip, s_root) = (PI / 2.0 - 2.0 * tan_a, PI / 2.0 + 2.5 * tan_a);
        let tooth = (s_tip + s_root) * 4.5;
        let bar = 20.0 * PI * 5.0;
        assert!((area - (bar + 10.0 * tooth)).abs() < 1e-9, "{area}");
        // Teeth are half the pitch thick at the pitch line: the flank crosses y = 0 at x ± π m / 4.
        let [x0, y0] = pts[2];
        let [x1, y1] = pts[3];
        let x_at_pitch = x0 + (x1 - x0) * (0.0 - y0) / (y1 - y0);
        assert!((x_at_pitch - (r.tooth_centre(9) + PI / 2.0)).abs() < 1e-12);
        // Flank slope is the pressure angle.
        assert!((((x0 - x1) / (y1 - y0)).atan() - 20f64.to_radians()).abs() < 1e-12);
    }

    #[test]
    fn pinion_sits_on_the_pitch_line_with_a_gap_over_the_rack_tooth() {
        let r = rack(10);
        fn inside(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
            let mut odd = false;
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                    odd = !odd;
                }
            }
            odd
        }
        let rack_pts = r.profile().unwrap();
        for z in [8, 12, 13, 20, 40] {
            let g = r.pinion(z, 12);
            let (pts, c) = r.pinion_in_mesh(&g, 5).unwrap();
            assert!((c[1] - g.circles().pitch).abs() < 1e-12);
            // No interference either way.
            for &p in &pts {
                assert!(!inside(&rack_pts, p), "z={z}: pinion point {p:?} inside the rack");
            }
            for &p in &rack_pts {
                assert!(!inside(&pts, p), "z={z}: rack corner {p:?} inside the pinion");
            }
            // And they are in mesh, not just apart: some pinion tooth tip reaches below the
            // rack's tip line (y = m), into a rack gap.
            assert!(pts.iter().any(|p| p[1] < 2.0 - 0.5), "z={z}: pinion does not reach into the rack");
        }
    }

    #[test]
    fn rack_refuses_hostile_input() {
        for r in [
            Rack { teeth: 0, ..rack(1) },
            Rack { teeth: 501, ..rack(1) },
            Rack { module: f64::NAN, ..rack(1) },
            Rack { pressure_angle: 40.0, ..rack(1) },
            Rack { back: 0.0, ..rack(1) },
            Rack { backlash: 2.0, ..rack(1) },
        ] {
            assert!(r.profile().is_err(), "{r:?}");
        }
    }

    fn hypoid() -> Hypoid {
        Hypoid {
            gear_teeth: 37,
            pinion_teeth: 11,
            module: 2.0,
            pressure_angle: 20.0,
            spiral_angle: 30.0,
            offset: 8.0,
            backlash: 0.0,
            flank_points: 8,
            face_width: 0.0,
        }
    }

    #[test]
    fn hypoid_sizing_follows_the_first_order_rules() {
        let h = hypoid();
        let (g, p) = h.members().unwrap();
        let eps = (8.0f64 / 37.0).asin();
        assert!((p.spiral - g.spiral - eps).abs() < 1e-12);
        // Same normal module: heel transverse module × cos(spiral) is equal.
        assert!((g.bevel.module * g.spiral.cos() - p.bevel.module * p.spiral.cos()).abs() < 1e-12);
        assert!(p.bevel.module > 2.0, "the offset enlarges the pinion");
        // Pitch cones still complement each other.
        assert!((g.bevel.pitch_angle() + p.bevel.pitch_angle() - PI / 2.0).abs() < 1e-12);
        assert_eq!(g.bevel.face(), p.bevel.face());
        // Twist puts the teeth at the spiral angle on the mean cone: the turn per axial length,
        // over the face's axial length F·cos δ, moves the mean pitch point F·tan β sideways.
        for m in [&g, &p] {
            let rm = m.bevel.pitch_radius() * (1.0 - m.bevel.face() / (2.0 * m.bevel.cone_distance()));
            let rate = m.twist / m.bevel.axial_length();
            let face_axial = m.bevel.face() * m.bevel.pitch_angle().cos();
            assert!(((rate * face_axial * rm / m.bevel.face()).atan() - m.spiral).abs() < 1e-12);
            assert!(m.bevel.profile().is_ok());
        }
        // No offset gives a spiral bevel pair with equal spiral angles.
        let (g0, p0) = Hypoid { offset: 0.0, ..hypoid() }.members().unwrap();
        assert!((g0.spiral - p0.spiral).abs() < 1e-12);
        assert!((g0.bevel.module - p0.bevel.module).abs() < 1e-12);
    }

    #[test]
    fn hypoid_refuses_hostile_input() {
        for h in [
            Hypoid { gear_teeth: 3, ..hypoid() },
            Hypoid { pinion_teeth: 40, ..hypoid() },
            Hypoid { spiral_angle: 60.0, ..hypoid() },
            Hypoid { offset: 100.0, ..hypoid() },
            Hypoid { offset: f64::NAN, ..hypoid() },
            Hypoid { spiral_angle: 45.0, offset: 18.0, ..hypoid() },
            Hypoid { face_width: 1000.0, ..hypoid() },
        ] {
            assert!(h.members().is_err(), "{h:?}");
        }
    }

    fn ring(teeth: u32) -> InternalGear {
        InternalGear { teeth, module: 2.0, pressure_angle: 20.0, backlash: 0.0, flank_points: 8, rim: 5.0 }
    }

    #[test]
    fn internal_teeth_point_inwards_and_spaces_match_an_external_tooth() {
        let g = ring(60);
        let c = g.circles();
        let pts = g.profile(0.0).unwrap();
        simple_ccw(&pts, c.tip, c.root);
        let rmin = pts.iter().map(|&p| polar(p).0).fold(f64::MAX, f64::min);
        let rmax = pts.iter().map(|&p| polar(p).0).fold(0.0, f64::max);
        assert!((rmin - 58.0).abs() < 1e-9 && (rmax - 62.5).abs() < 1e-9);
        // A tooth is centred on +x: the innermost points straddle angle 0.
        let tip_angles: Vec<f64> = pts.iter().filter(|&&p| (polar(p).0 - c.tip).abs() < 1e-9).map(|&p| p[1].atan2(p[0])).collect();
        assert!(tip_angles.iter().any(|a| *a < 0.0 && *a > -0.1) && tip_angles.iter().any(|a| *a > 0.0 && *a < 0.1));
        assert!((g.outer_radius() - 67.5).abs() < 1e-12);
    }

    #[test]
    fn a_pinion_meshes_inside_the_ring_without_interference() {
        fn inside(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
            let mut odd = false;
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                    odd = !odd;
                }
            }
            odd
        }
        // Zero-backlash flanks touch at the pitch point; a little backlash keeps polygon rounding
        // from reading as a clash.
        let g = InternalGear { backlash: 0.05, ..ring(60) };
        let ring_pts = g.profile(0.0).unwrap();
        for z in [18, 24, 40] {
            let pin = SpurGear { teeth: z, module: 2.0, pressure_angle: 20.0, helix_angle: 0.0, backlash: 0.05, flank_points: 12, mods: Mods::default() };
            // Pinion centred inside, touching the ring's pitch circle on +x, with a tooth pointing
            // at the ring's space... the ring has a tooth on +x, so the pinion puts a gap there.
            let cx = g.circles().pitch - pin.circles().pitch;
            let rot = PI / f64::from(z);
            let pp: Vec<[f64; 2]> = pin
                .profile()
                .unwrap()
                .iter()
                .map(|p| [p[0] * rot.cos() - p[1] * rot.sin() + cx, p[0] * rot.sin() + p[1] * rot.cos()])
                .collect();
            // Every pinion point is inside the ring's hole (not in the ring's material), and no
            // ring point is inside the pinion.
            for &p in &pp {
                assert!(inside(&ring_pts, p), "z={z}: pinion point {p:?} in the ring");
            }
            for &p in &ring_pts {
                assert!(!inside(&pp, p), "z={z}: ring point {p:?} in the pinion");
            }
            // In mesh: the pinion reaches past the ring's tip circle.
            assert!(pp.iter().any(|p| polar(*p).0 > g.circles().tip + 0.5), "z={z}");
            // And the check has teeth: turned half a tooth, tooth meets tooth.
            let wrong: Vec<[f64; 2]> = pin.profile().unwrap().iter().map(|p| [p[0] + cx, p[1]]).collect();
            assert!(wrong.iter().any(|&p| !inside(&ring_pts, p)), "z={z}: clash not detected");
        }
    }

    #[test]
    fn internal_refuses_hostile_input() {
        for g in [
            InternalGear { teeth: 5, ..ring(60) },
            InternalGear { module: f64::NAN, ..ring(60) },
            InternalGear { pressure_angle: 5.0, ..ring(60) },
            InternalGear { rim: 0.0, ..ring(60) },
            InternalGear { backlash: 3.0, ..ring(60) },
        ] {
            assert!(g.profile(0.0).is_err(), "{g:?}");
        }
    }

    fn inside_poly(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut odd = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                odd = !odd;
            }
        }
        odd
    }

    fn planetary(zs: u32, zp: u32, n: u32) -> Planetary {
        Planetary { sun_teeth: zs, planet_teeth: zp, planets: n, module: 2.0, pressure_angle: 20.0, backlash: 0.05, flank_points: 12, rim: 5.0, mods: Mods::default() }
    }

    #[test]
    fn every_planet_meshes_with_sun_and_ring() {
        for (zs, zp, n) in [(12, 18, 3), (24, 12, 4), (20, 16, 2), (30, 15, 5), (17, 13, 3)] {
            let p = planetary(zs, zp, n);
            let ((sun, _), planets, (ring, _)) = p.layout().unwrap();
            assert_eq!(planets.len(), n as usize);
            for (i, (pl, c)) in planets.iter().enumerate() {
                assert!((polar(*c).0 - p.carrier_radius()).abs() < 1e-9);
                for &q in pl {
                    assert!(!inside_poly(&sun, q), "{zs}/{zp}/{n} planet {i} point in the sun");
                    assert!(inside_poly(&ring, q), "{zs}/{zp}/{n} planet {i} point in the ring");
                }
                for &q in &sun {
                    assert!(!inside_poly(pl, q), "{zs}/{zp}/{n} sun point in planet {i}");
                }
                for &q in &ring {
                    assert!(!inside_poly(pl, q), "{zs}/{zp}/{n} ring point in planet {i}");
                }
                // Engaged both sides: reaches into the sun's tooth spaces and the ring's.
                let rs = p.spur(zs).circles().tip;
                assert!(pl.iter().any(|q| polar(*q).0 < rs - 0.5), "planet {i} misses the sun");
                assert!(pl.iter().any(|q| polar(*q).0 > p.ring().circles().tip + 0.5), "planet {i} misses the ring");
            }
        }
    }

    #[test]
    fn a_planet_turned_half_a_tooth_is_caught() {
        let p = planetary(12, 18, 3);
        let ((sun, _), planets, (ring, _)) = p.layout().unwrap();
        let (pl, c) = &planets[0];
        let t = PI / 18.0;
        let turned: Vec<[f64; 2]> = pl
            .iter()
            .map(|q| {
                let (x, y) = (q[0] - c[0], q[1] - c[1]);
                [x * t.cos() - y * t.sin() + c[0], x * t.sin() + y * t.cos() + c[1]]
            })
            .collect();
        assert!(turned.iter().any(|&q| inside_poly(&sun, q) || !inside_poly(&ring, q)));
    }

    #[test]
    fn planetary_checks_assembly_and_clearance() {
        assert_eq!(planetary(12, 18, 3).ring_teeth(), 48);
        assert!((planetary(12, 18, 3).ratio() - 5.0).abs() < 1e-12);
        // 12 + 48 = 60 does not divide by 7.
        assert_eq!(planetary(12, 18, 7).layout().unwrap_err().0, "planets");
        // 6 planets of 18 teeth around a 12-tooth sun collide (60 divides by 6).
        assert_eq!(planetary(12, 18, 6).layout().unwrap_err().0, "planets");
        assert_eq!(planetary(3, 18, 3).layout().unwrap_err().0, "sun_teeth");
    }

    fn cyc(z: u32, mate: u32) -> CycloidalGear {
        CycloidalGear { teeth: z, mate_teeth: mate, module: 1.0, backlash: 0.03, flank_points: 16 }
    }

    #[test]
    fn cycloidal_addendum_is_an_epicycloid_and_dedendum_radial() {
        let g = cyc(60, 10);
        let pts = g.profile().unwrap();
        simple_ccw(&pts, g.root_radius(), g.pitch_radius() + 1.0);
        let (flank, tip) = g.flank();
        // Radial below the pitch circle: same half angle at the root and the pitch circle.
        assert!((flank[0].1 - flank[1].1).abs() < 1e-15);
        assert!((flank[1].0 - g.pitch_radius()).abs() < 1e-12);
        // Each epicycloid point is at distance b from a rolling-circle centre on radius r + b,
        // and the circle has rolled without slipping.
        let (r, b) = (g.pitch_radius(), 10.0 / 4.0);
        for &(rr, psi) in &flank[1..] {
            let ang = (PI * 1.0 / 2.0 - 0.03) / (2.0 * r) - psi;
            let p = [rr * ang.cos(), rr * ang.sin()];
            // Solve for φ by the angle of the rolling circle's centre: try a fine search.
            let best = (0..20000)
                .map(|i| {
                    let phi = i as f64 * 1e-5;
                    let c = [(r + b) * phi.cos(), (r + b) * phi.sin()];
                    ((p[0] - c[0]).hypot(p[1] - c[1]) - b).abs()
                })
                .fold(f64::MAX, f64::min);
            assert!(best < 1e-3, "{best}");
        }
        assert!(tip <= r + 1.0 + 1e-9);
    }

    #[test]
    fn cycloidal_pairs_mesh_without_interference() {
        for (z1, z2) in [(60, 10), (48, 8), (30, 30), (12, 64)] {
            let g = cyc(z1, z2);
            let ((a, _), (b, c)) = g.pair().unwrap();
            assert!((c[0] - (z1 + z2) as f64 / 2.0).abs() < 1e-12);
            for &p in &b {
                assert!(!inside_poly(&a, p), "{z1}/{z2}: mate point {p:?} in the gear");
            }
            for &p in &a {
                assert!(!inside_poly(&b, p), "{z1}/{z2}: gear point {p:?} in the mate");
            }
            // Engaged: the mate reaches inside the gear's tip circle.
            assert!(b.iter().any(|p| polar(*p).0 < g.tip_radius() - 0.3), "{z1}/{z2}");
            // Turned half a tooth, it clashes.
            let turned: Vec<[f64; 2]> = b
                .iter()
                .map(|q| {
                    let t = PI / z2 as f64;
                    let (x, y) = (q[0] - c[0], q[1] - c[1]);
                    [x * t.cos() - y * t.sin() + c[0], x * t.sin() + y * t.cos() + c[1]]
                })
                .collect();
            assert!(turned.iter().any(|&p| inside_poly(&a, p)), "{z1}/{z2}: clash not caught");
        }
    }

    fn drive() -> CycloidalDrive {
        CycloidalDrive { pins: 12, pin_circle: 30.0, pin_radius: 3.0, eccentricity: 1.5, lobe_points: 80 }
    }

    fn dist_to_outline(poly: &[[f64; 2]], p: [f64; 2]) -> f64 {
        (0..poly.len())
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let u = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (a[0] + u * dx - p[0]).hypot(a[1] + u * dy - p[1])
            })
            .fold(f64::MAX, f64::min)
    }

    #[test]
    fn cycloid_disc_touches_every_pin_and_crosses_none() {
        for d in [drive(), CycloidalDrive { pins: 20, pin_circle: 40.0, pin_radius: 2.5, eccentricity: 1.0, ..drive() }] {
            let disc: Vec<[f64; 2]> = d.disc().unwrap().iter().map(|p| [p[0] + d.eccentricity, p[1]]).collect();
            simple_ccw(&disc.iter().map(|p| [p[0] - d.eccentricity, p[1]]).collect::<Vec<_>>(), 0.0, 1e9);
            for k in 0..d.pins {
                let th = 2.0 * PI * f64::from(k) / f64::from(d.pins);
                let c = [d.pin_circle * th.cos(), d.pin_circle * th.sin()];
                assert!(!inside_poly(&disc, c), "pin {k} centre inside the disc");
                let gap = dist_to_outline(&disc, c);
                // Chord error only: it falls as 1/points² (0.0045 mm at 80 points per lobe).
                assert!((gap - d.pin_radius).abs() < 0.006, "pin {k}: {gap}");
            }
            // The housing bore's pins are the same pins: the disc stays inside the bore.
            let bore = d.housing_bore().unwrap();
            for &p in &disc {
                assert!(inside_poly(&bore, [p[0] * 0.999, p[1] * 0.999]), "disc point {p:?} in the housing");
            }
            // Each pin's arc reaches a little further round than where it meets the pin circle,
            // so the bore is not star-shaped about the centre; check it never crosses itself.
            assert!(bore.iter().all(|p| {
                let r = polar(*p).0;
                r >= d.pin_circle - d.pin_radius - 1e-9 && r <= d.pin_circle + 1e-9
            }));
            let n = bore.len();
            let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            for i in 0..n {
                for j in i + 2..n {
                    if i == 0 && j == n - 1 {
                        continue;
                    }
                    let (a, b, c, e) = (bore[i], bore[(i + 1) % n], bore[j], bore[(j + 1) % n]);
                    let hit = cross(a, b, c) * cross(a, b, e) < 0.0 && cross(c, e, a) * cross(c, e, b) < 0.0;
                    assert!(!hit, "bore segments {i} and {j} cross");
                }
            }
        }
    }

    #[test]
    fn cycloidal_drive_refuses_impossible_sizes() {
        for d in [
            CycloidalDrive { pins: 2, ..drive() },
            CycloidalDrive { eccentricity: 3.0, ..drive() },
            CycloidalDrive { pin_radius: 7.0, ..drive() },
            CycloidalDrive { pin_circle: f64::NAN, ..drive() },
            CycloidalDrive { eccentricity: 2.4, pin_radius: 6.0, ..drive() },
        ] {
            assert!(d.disc().is_err(), "{d:?}");
        }
    }

    fn modded(z: u32, mods: Mods) -> SpurGear {
        SpurGear { flank_points: 12, mods, ..gear(z) }
    }

    fn circumradius(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
        let (ab, bc, ca) = ((a[0] - b[0]).hypot(a[1] - b[1]), (b[0] - c[0]).hypot(b[1] - c[1]), (c[0] - a[0]).hypot(c[1] - a[1]));
        let area2 = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
        ab * bc * ca / (2.0 * area2)
    }

    #[test]
    fn profile_shift_moves_the_tooth_out_and_thickens_it() {
        let x = 0.4;
        let g = modded(12, Mods { shift: x, ..Mods::default() });
        let c = g.circles();
        assert!((c.tip - (12.0 + 2.0 * 1.4)).abs() < 1e-12);
        assert!((c.root - (12.0 - 2.0 * 0.85)).abs() < 1e-12);
        // Thickness at the pitch circle: m(π/2 + 2x·tanα).
        let a = 20f64.to_radians();
        let psi_base = (PI * 2.0 / 2.0 + 2.0 * x * a.tan() * 2.0) / (2.0 * 12.0) + inv(a);
        let arc = 2.0 * (psi_base - inv((c.base / c.pitch).acos())) * c.pitch;
        assert!((arc - 2.0 * (PI / 2.0 + 2.0 * x * a.tan())).abs() < 1e-9);
        simple_ccw(&g.profile().unwrap(), c.root, c.tip);
        // Undercut: 12 teeth needs about x = 0.3 at 20°.
        let need = gear(12).shift_to_avoid_undercut();
        assert!((need - (1.0 - 12.0 * a.sin().powi(2) / 2.0)).abs() < 1e-12);
        assert!(f64::from(12) >= modded(12, Mods { shift: need, ..Mods::default() }).min_teeth_without_undercut() - 1e-9);
        // Centre distance: unchanged when the shifts cancel, larger when they add.
        assert!((gear(12).centre_distance_with(24, 0.0) - 36.0).abs() < 1e-9);
        assert!((modded(12, Mods { shift: 0.3, ..Mods::default() }).centre_distance_with(24, -0.3) - 36.0).abs() < 1e-9);
        let aw = modded(12, Mods { shift: 0.3, ..Mods::default() }).centre_distance_with(24, 0.0);
        let alpha_w = (36.0 * a.cos() / aw).acos();
        assert!((inv(alpha_w) - (inv(a) + 2.0 * a.tan() * 0.3 / 36.0)).abs() < 1e-12);
        assert!(aw > 36.0);
        // Too much shift points the teeth.
        assert!(modded(8, Mods { shift: 1.2, ..Mods::default() }).profile().is_err());
    }

    #[test]
    fn root_fillet_is_a_tangent_arc_of_the_given_radius() {
        for (z, rho_m) in [(12, 0.38), (20, 0.38), (40, 0.25), (80, 0.38)] {
            let g = modded(z, Mods { root_fillet: rho_m, ..Mods::default() });
            let c = g.circles();
            let pts = g.profile().unwrap();
            simple_ccw(&pts, c.root, c.tip);
            // The first points of tooth 0 are the fillet: on the root circle, then an arc of radius ρ.
            assert!((polar(pts[0]).0 - c.root).abs() < 1e-9, "z={z}");
            let rho = rho_m * 2.0;
            for k in 0..4 {
                let r = circumradius(pts[k], pts[k + 1], pts[k + 2]);
                assert!((r - rho).abs() < 1e-6, "z={z}: arc radius {r} vs {rho}");
            }
            // The fillet moves the root point into the tooth space (further from tooth 0's centre
            // at angle 0), shortening the root land.
            let sharp = gear(z).profile().unwrap();
            assert!(pts[0][1].atan2(pts[0][0]) < sharp[0][1].atan2(sharp[0][0]), "z={z}");
        }
        // The 0.6 × module cap fits standard gaps; the fit check itself refuses a fillet wider
        // than the space.
        let g = gear(20);
        let c = g.circles();
        let flank = involute_flank(&c, 20f64.to_radians(), PI / 40.0, 8).unwrap();
        assert!(root_fillet(&flank, c.root, 0.76, 20.0).is_ok());
        assert_eq!(root_fillet(&flank, c.root, 6.0, 20.0).unwrap_err().0, "root_fillet");
    }

    #[test]
    fn tip_relief_thins_only_the_top_of_the_flank() {
        let plain = modded(30, Mods::default());
        let g = modded(30, Mods { tip_relief: 0.04, relief_length: 0.5, ..Mods::default() });
        let (p0, p1) = (plain.profile().unwrap(), g.profile().unwrap());
        let c = g.circles();
        let start = c.tip - 0.5 * (c.tip - c.pitch);
        // Points below the start match the unrelieved flank exactly.
        let below = |pts: &[[f64; 2]]| pts.iter().take(14).filter(|p| polar(**p).0 < start - 1e-6).count();
        assert_eq!(below(&p0), below(&p1));
        for k in 0..below(&p1) {
            assert!((p0[k][0] - p1[k][0]).abs() < 1e-12 && (p0[k][1] - p1[k][1]).abs() < 1e-12);
        }
        // At the tip each flank has lost 0.04 mm of arc.
        let tip_half = |pts: &[[f64; 2]]| {
            pts.iter().take(30).filter(|p| (polar(**p).0 - c.tip).abs() < 1e-9).map(|p| p[1].atan2(p[0])).fold(f64::MAX, f64::min).abs()
        };
        assert!(((tip_half(&p0) - tip_half(&p1)) * c.tip - 0.04).abs() < 1e-9);
        // More than 0.2 × module is refused.
        assert_eq!(modded(30, Mods { tip_relief: 0.5, ..Mods::default() }).profile().unwrap_err().0, "tip_relief");
    }

    #[test]
    fn modified_pinions_still_mesh_with_the_rack() {
        let r = Rack { backlash: 0.02, ..rack(10) };
        let rack_pts = r.profile().unwrap();
        for mods in [
            Mods { shift: 0.5, ..Mods::default() },
            Mods { root_fillet: 0.38, tip_relief: 0.06, ..Mods::default() },
            Mods { shift: 0.3, root_fillet: 0.3, tip_relief: 0.04, relief_length: 0.6 },
        ] {
            for z in [10, 14, 24] {
                let g = r.pinion_with(z, 12, mods.clone());
                let (pts, cen) = r.pinion_in_mesh(&g, 5).unwrap();
                assert!((cen[1] - (g.circles().pitch + mods.shift * 2.0)).abs() < 1e-12);
                for &p in &pts {
                    assert!(!inside_poly(&rack_pts, p), "z={z} {mods:?}: pinion point in the rack");
                }
                for &p in &rack_pts {
                    assert!(!inside_poly(&pts, p), "z={z} {mods:?}: rack point in the pinion");
                }
                assert!(pts.iter().any(|p| p[1] < 2.0 - 0.5), "z={z} {mods:?}: not engaged");
            }
        }
    }

    #[test]
    fn mods_refuse_hostile_values() {
        for m in [
            Mods { shift: 5.0, ..Mods::default() },
            Mods { shift: f64::NAN, ..Mods::default() },
            Mods { root_fillet: -0.1, ..Mods::default() },
            Mods { tip_relief: 10.0, ..Mods::default() },
            Mods { relief_length: 2.0, ..Mods::default() },
        ] {
            assert!(modded(20, m.clone()).profile().is_err(), "{m:?}");
        }
    }

    #[test]
    fn filleted_relieved_planetary_still_meshes() {
        let p = Planetary { mods: Mods { root_fillet: 0.38, tip_relief: 0.05, ..Mods::default() }, ..planetary(12, 18, 3) };
        let ((sun, _), planets, (ring, _)) = p.layout().unwrap();
        for (pl, _) in &planets {
            for &q in pl {
                assert!(!inside_poly(&sun, q) && inside_poly(&ring, q));
            }
            for &q in sun.iter().chain(&ring) {
                assert!(!inside_poly(pl, q));
            }
        }
        assert_eq!(Planetary { mods: Mods { shift: 0.2, ..Mods::default() }, ..planetary(12, 18, 3) }.layout().unwrap_err().0, "profile_shift");
    }

    /// A cone gear as SolidCraft sweeps it: the back-face section, shrinking towards the apex
    /// and turning by `twist` (radians) in proportion to the axial travel.
    struct Cone<'a> {
        b: &'a BevelGear,
        section: Vec<[f64; 2]>,
        twist: f64,
    }

    impl Cone<'_> {
        fn at(&self, c: f64) -> (f64, f64) {
            let f = c / self.b.axial_length();
            (1.0 - (1.0 - self.b.toe_scale()) * f, self.twist * f)
        }
        /// Whether a point in the gear's own frame is inside it.
        fn contains(&self, p: [f64; 3]) -> bool {
            if p[2] < 0.0 || p[2] > self.b.axial_length() || !self.b.kept(p[0].hypot(p[1]), p[2]) {
                return false;
            }
            let (s, a) = self.at(p[2]);
            let (sn, cs) = (-a).sin_cos();
            inside_poly(&self.section, [(p[0] * cs - p[1] * sn) / s, (p[0] * sn + p[1] * cs) / s])
        }
        /// How far a point inside sits from the surface, mm.
        fn depth(&self, p: [f64; 3]) -> f64 {
            let (s, a) = self.at(p[2]);
            let (sn, cs) = (-a).sin_cos();
            let q = [(p[0] * cs - p[1] * sn) / s, (p[0] * sn + p[1] * cs) / s];
            let n = self.section.len();
            (0..n)
                .map(|i| {
                    let (a, b) = (self.section[i], self.section[(i + 1) % n]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let u = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    (a[0] + u * dx - q[0]).hypot(a[1] + u * dy - q[1])
                })
                .fold(f64::MAX, f64::min)
                * s
        }
        /// Points on its whole surface: the section's outline at `steps` + 1 stations.
        fn surface(&self, steps: usize) -> Vec<[f64; 3]> {
            let l = self.b.axial_length();
            let mut out = Vec::new();
            for k in 0..=steps {
                let c = l * k as f64 / steps as f64;
                let (s, a) = self.at(c);
                let (sn, cs) = a.sin_cos();
                out.extend(self.section.iter().map(|v| [s * (v[0] * cs - v[1] * sn), s * (v[0] * sn + v[1] * cs), c]));
            }
            // Only what the cone trims keep is surface.
            out.retain(|p| self.b.kept(p[0].hypot(p[1]), p[2]));
            out
        }
    }

    fn inverse(fr: &Frame, p: [f64; 3]) -> [f64; 3] {
        let d = [p[0] - fr.origin[0], p[1] - fr.origin[1], p[2] - fr.origin[2]];
        let dot = |a: [f64; 3]| a[0] * d[0] + a[1] * d[1] + a[2] * d[2];
        [dot(fr.x), dot(fr.y), dot(fr.z)]
    }

    fn turned_frame(fr: &Frame, by: f64) -> Frame {
        let (s, c) = by.sin_cos();
        let mix = |a: [f64; 3], b: [f64; 3], p: f64, q: f64| [p * a[0] + q * b[0], p * a[1] + q * b[1], p * a[2] + q * b[2]];
        Frame { x: mix(fr.x, fr.y, c, s), y: mix(fr.x, fr.y, -s, c), ..*fr }
    }

    /// (points of either gear inside the other, deepest such point in mm).
    fn clash(gear: &Cone, pinion: &Cone, fr: &Frame) -> (usize, f64) {
        let mut n = 0;
        let mut deepest: f64 = 0.0;
        for p in pinion.surface(24).into_iter().map(|q| fr.apply(q)).filter(|&w| gear.contains(w)) {
            n += 1;
            deepest = deepest.max(gear.depth(p));
        }
        for p in gear.surface(24).into_iter().map(|q| inverse(fr, q)).filter(|&w| pinion.contains(w)) {
            n += 1;
            deepest = deepest.max(pinion.depth(p));
        }
        (n, deepest)
    }

    #[test]
    fn straight_bevel_pairs_mesh_along_the_whole_face() {
        for (z1, z2) in [(20, 20), (20, 40), (12, 36), (15, 45)] {
            let g = BevelGear { teeth: z2, mate_teeth: z1, module: 2.0, pressure_angle: 20.0, backlash: 0.1, flank_points: 10, face_width: 0.0 };
            let p = BevelGear { teeth: z1, mate_teeth: z2, face_width: g.face(), ..g.clone() };
            let (gc, pc) = (Cone { b: &g, section: g.profile().unwrap(), twist: 0.0 }, Cone { b: &p, section: p.profile().unwrap(), twist: 0.0 });
            let fr = bevel_pair_frame(&g, &p, 0.0, 0.0, 0.0);
            // Rigid: orthonormal and right-handed.
            for (a, b) in [(fr.x, fr.y), (fr.y, fr.z), (fr.z, fr.x)] {
                assert!((a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).abs() < 1e-12);
            }
            assert_eq!(clash(&gc, &pc, &fr).0, 0, "{z1}:{z2}: teeth inside the mate");
            // The pitch cones touch: the pinion's mid-face pitch circle passes through the gear's
            // mid-face pitch point (whatever the pinion's turn).
            let (rp, zp) = p.mid_pitch_point();
            let (rg, zg) = g.mid_pitch_point();
            let nearest = (0..3600)
                .map(|k| {
                    let a = 2.0 * PI * f64::from(k) / 3600.0;
                    let w = fr.apply([rp * a.cos(), rp * a.sin(), zp]);
                    (w[0] - rg).hypot(w[1]).hypot(w[2] - zg)
                })
                .fold(f64::MAX, f64::min);
            assert!(nearest < 1e-2, "{z1}:{z2}: {nearest}");
            // And the check has teeth: half a tooth out of phase, they clash deep.
            let (n, deep) = clash(&gc, &pc, &turned_frame(&fr, PI / f64::from(z1)));
            assert!(n > 100 && deep > 0.5, "{z1}:{z2}: {n} {deep}");
        }
    }

    #[test]
    fn a_straight_hypoid_pair_meshes_and_spiral_overlap_stays_bounded() {
        // Spiral angle 0 and offset 0: a straight bevel pair built through the hypoid sizing.
        let base = Hypoid {
            gear_teeth: 37,
            pinion_teeth: 11,
            module: 2.0,
            pressure_angle: 20.0,
            spiral_angle: 0.0,
            offset: 0.0,
            backlash: 0.1,
            flank_points: 10,
            face_width: 0.0,
        };
        let pair = |h: &Hypoid| {
            let (g, p) = h.members().unwrap();
            let (gt, pt) = (g.twist, -p.twist); // right-hand gear, left-hand pinion
            let fr = bevel_pair_frame(&g.bevel, &p.bevel, h.offset, gt, pt);
            let gc = Cone { b: &g.bevel, section: g.bevel.profile().unwrap(), twist: gt };
            let pc = Cone { b: &p.bevel, section: p.bevel.profile().unwrap(), twist: pt };
            clash(&gc, &pc, &fr)
        };
        assert_eq!(pair(&base).0, 0);
        // Spiral teeth swept and twisted from a Tredgold profile are not generated flanks: they
        // overlap, both ways (measured 0.85–1.16 module over spiral 5–40°, offset 4–12; 0.22 at
        // 5° without offset; `measure_spiral_overlap_grid`). The entry's warning says "around one
        // module (up to 1.2)"; keep it true.
        for (spiral, offset) in [(10.0, 0.0), (20.0, 4.0), (30.0, 0.0), (30.0, 8.0), (40.0, 4.0)] {
            let (_, deep) = pair(&Hypoid { spiral_angle: spiral, offset, ..base.clone() });
            assert!(deep < 1.3 * 2.0, "spiral {spiral}, offset {offset}: {deep} mm");
        }
    }

    /// Prints how deep spiral pairs overlap: `cargo test --release measure_spiral -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn measure_spiral_overlap_grid() {
        let mut worst: f64 = 0.0;
        for spiral in [5.0, 10.0, 20.0, 30.0, 40.0] {
            for offset in [0.0, 4.0, 8.0, 12.0] {
                let h = Hypoid { gear_teeth: 37, pinion_teeth: 11, module: 2.0, pressure_angle: 20.0, spiral_angle: spiral, offset, backlash: 0.1, flank_points: 10, face_width: 0.0 };
                let Ok((g, p)) = h.members() else { continue };
                let (gt, pt) = (g.twist, -p.twist);
                let fr = bevel_pair_frame(&g.bevel, &p.bevel, offset, gt, pt);
                let gc = Cone { b: &g.bevel, section: g.bevel.profile().unwrap(), twist: gt };
                let pc = Cone { b: &p.bevel, section: p.bevel.profile().unwrap(), twist: pt };
                let (_, d) = clash(&gc, &pc, &fr);
                worst = worst.max(d / 2.0);
                println!("spiral {spiral:4} E={offset:4}: {:.2} module", d / 2.0);
            }
        }
        println!("WORST {worst:.2} module");
    }
}

