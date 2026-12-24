//! The maths of the studio's tables (see `environment.rs`): the studio itself, its
//! prefiltered maps, the environment-BRDF table, and their texels as half floats.
//!
//! `build.rs` compiles this file as a module of its own and writes the tables once per build; the
//! crate reads only the sizes here, and its tests the rest. So it uses nothing but `std`, and
//! everything in it has to be used by the build script.

use std::f32::consts::PI;

/// The studio's map width, sampled 2 × 2 per texel: twice the specular map's, as `prefilter` reads.
const STUDIO_WIDTH: usize = 2 * SPECULAR_WIDTH;

/// The environment-BRDF table: `DFG_SIZE` × `DFG_SIZE` over (n·v, perceptual roughness), at
/// texel centres as the Khronos glTF-IBL-Sampler writes its `LUT`; the size is Filament's (`FILAMENT_DFG_LUT_SIZE`).
pub(super) const DFG_SIZE: usize = 128;
/// Hammersley samples per table texel: the fewest (of 512, 1024, 2048) within 0.01 of Khronos's table.
pub(super) const DFG_SAMPLES: u32 = 1024;

/// Mips of the specular map: 256 × 128 (a mirror) down to 8 × 4 (roughness 1).
pub(super) const SPECULAR_LEVELS: u32 = 6;
pub(super) const SPECULAR_WIDTH: usize = 256;
pub(super) const IRRADIANCE_WIDTH: usize = 32;
/// GGX samples per texel of each rough level.
const SAMPLES: u32 = 128;

/// The width of the specular map's mip `k`.
pub(super) fn specular_width(k: u32) -> usize {
    (SPECULAR_WIDTH >> k).max(4)
}

/// An equirectangular image in linear RGB, `width` × `width / 2`.
#[derive(Clone)]
pub(super) struct Equirect {
    pub width: usize,
    pub rgb: Vec<[f32; 3]>,
}

impl Equirect {
    fn height(&self) -> usize {
        self.width / 2
    }

    fn at(&self, x: usize, y: usize) -> [f32; 3] {
        self.rgb.get(y.min(self.height() - 1) * self.width + x % self.width).copied().unwrap_or([0.0; 3])
    }

    /// Half the size, each texel the mean of four.
    fn halved(&self) -> Equirect {
        let width = (self.width / 2).max(2);
        let mut rgb = Vec::with_capacity(width * width / 2);
        for y in 0..width / 2 {
            for x in 0..width {
                let q = [self.at(2 * x, 2 * y), self.at(2 * x + 1, 2 * y), self.at(2 * x, 2 * y + 1), self.at(2 * x + 1, 2 * y + 1)];
                rgb.push(std::array::from_fn(|c| q.iter().map(|t| t[c]).sum::<f32>() / 4.0));
            }
        }
        Equirect { width, rgb }
    }

    /// Bilinear radiance along the unit direction `d`.
    pub(super) fn sample(&self, d: [f32; 3]) -> [f32; 3] {
        let (u, v) = uv(d);
        let (w, h) = (self.width as f32, self.height() as f32);
        let (fx, fy) = (u * w - 0.5, (v * h - 0.5).clamp(0.0, h - 1.0));
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let x0 = (x0 as i64).rem_euclid(self.width as i64) as usize;
        let y0 = y0 as usize;
        let (a, b, c, e) = (self.at(x0, y0), self.at(x0 + 1, y0), self.at(x0, y0 + 1), self.at(x0 + 1, y0 + 1));
        std::array::from_fn(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + e[i] * tx) * ty)
    }
}

/// Where the unit direction `d` lands on an equirectangular map, in 0..1 (see the module).
pub(super) fn uv(d: [f32; 3]) -> (f32, f32) {
    (0.5 + d[0].atan2(-d[2]) / (2.0 * PI), d[1].clamp(-1.0, 1.0).acos() / PI)
}

/// The direction at the centre of texel (`x`, `y`) of a `width` × `width / 2` map.
pub(super) fn direction(x: usize, y: usize, width: usize) -> [f32; 3] {
    let phi = ((x as f32 + 0.5) / width as f32 - 0.5) * 2.0 * PI;
    let theta = (y as f32 + 0.5) / (width / 2) as f32 * PI;
    [theta.sin() * phi.sin(), theta.cos(), -theta.sin() * phi.cos()]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn normalized(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt().max(1e-12);
    a.map(|c| c / l)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The `i`-th of `n` points of the Hammersley set in the unit square.
fn hammersley(i: u32, n: u32) -> (f32, f32) {
    (i as f32 / n as f32, i.reverse_bits() as f32 * (1.0 / 4_294_967_296.0))
}

/// A half vector of a GGX lobe about the z axis: the sine and cosine of its angle from the axis,
/// and the cosine and sine of its turn about it.
struct HalfVector {
    sin: f32,
    cos: f32,
    cos_phi: f32,
    sin_phi: f32,
}

/// The `samples` Hammersley half vectors of the GGX lobe whose squared alpha is `a2`. They depend
/// on nothing else, so one list serves every texel of a roughness: the build script that runs
/// this is not optimized, and the loops over them are most of its cost.
fn half_vectors(a2: f32, samples: u32) -> Vec<HalfVector> {
    (0..samples)
        .map(|i| {
            let (e1, e2) = hammersley(i, samples);
            let phi = 2.0 * PI * e1;
            let cos = ((1.0 - e2) / (1.0 + (a2 - 1.0) * e2)).sqrt();
            let sin = (1.0 - cos * cos).max(0.0).sqrt();
            HalfVector { sin, cos, cos_phi: phi.cos(), sin_phi: phi.sin() }
        })
        .collect()
}

/// The environment `source` seen through a GGX lobe of roughness `rough` about each texel's
/// direction (the split-sum's prefiltered radiance, with n = v = r), at `width`.
fn prefiltered(source: &Equirect, rough: f32, width: usize) -> Equirect {
    let a = (rough * rough).max(1e-4);
    let lobe = half_vectors(a * a, SAMPLES);
    let mut rgb = Vec::with_capacity(width * width / 2);
    for y in 0..width / 2 {
        for x in 0..width {
            let n = direction(x, y, width);
            let helper = if n[1].abs() < 0.999 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            let t = normalized(cross(helper, n));
            let b = cross(n, t);
            let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
            for s in &lobe {
                let h: [f32; 3] = std::array::from_fn(|c| t[c] * s.sin * s.cos_phi + b[c] * s.sin * s.sin_phi + n[c] * s.cos);
                let nh = dot(n, h);
                let l: [f32; 3] = std::array::from_fn(|c| 2.0 * nh * h[c] - n[c]);
                let nl = dot(n, l);
                if nl > 0.0 {
                    let radiance = source.sample(l);
                    for c in 0..3 {
                        sum[c] += radiance[c] * nl;
                    }
                    weight += nl;
                }
            }
            rgb.push(sum.map(|s| s / weight.max(1e-6)));
        }
    }
    Equirect { width, rgb }
}

/// `source` read (bilinear) at each texel's direction of a `width` map: a mirror's view.
fn resampled(source: &Equirect, width: usize) -> Equirect {
    let rgb = (0..width / 2).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| source.sample(direction(x, y, width))).collect();
    Equirect { width, rgb }
}

/// Cosine-weighted irradiance over π (so a Lambertian face's radiance is albedo × this) at
/// each texel's direction, from `source` (summed over its texels with their solid angles).
fn irradiance(source: &Equirect, width: usize) -> Equirect {
    let sw = source.width;
    let texels: Vec<([f32; 3], f32)> = (0..sw / 2)
        .flat_map(|y| (0..sw).map(move |x| (x, y)))
        .map(|(x, y)| {
            let theta = (y as f32 + 0.5) / (sw / 2) as f32 * PI;
            (direction(x, y, sw), (2.0 * PI / sw as f32) * (PI / (sw / 2) as f32) * theta.sin())
        })
        .collect();
    let mut rgb = Vec::with_capacity(width * width / 2);
    for y in 0..width / 2 {
        for x in 0..width {
            let n = direction(x, y, width);
            let mut sum = [0.0f32; 3];
            for (k, (d, omega)) in texels.iter().enumerate() {
                let c = dot(n, *d);
                if c > 0.0 {
                    let l = source.at(k % sw, k / sw);
                    for i in 0..3 {
                        sum[i] += l[i] * c * omega;
                    }
                }
            }
            rgb.push(sum.map(|s| s / PI));
        }
    }
    Equirect { width, rgb }
}

/// Which studio lights the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Light {
    /// The soft grey room with its softboxes.
    Studio = 1,
    /// The dark room of the classic look ([`classic_radiance`]).
    Classic = 2,
}

/// The classic studio: dark walls (above the horizon) and a grey floor, lit by hard-edged panels.
const CLASSIC_WALL: f32 = 0.05;
const CLASSIC_FLOOR: f32 = 0.3;
/// Its softbox over the part, on the ceiling plane y = 1 (x right, z toward the eye): the ranges of
/// x and z, and its radiance.
const CLASSIC_SOFTBOX: ([f32; 2], [f32; 2], f32) = ([-0.8, 0.8], [-0.6, 0.9], 1.58);
/// Its upright panels: azimuth centre and half width (degrees from the eye's direction, + to the
/// right), elevation range (degrees) and radiance.
const CLASSIC_PANELS: [(f32, f32, [f32; 2], f32); 3] =
    [(-71.0, 9.0, [-5.0, 55.0], 2.1), (180.0, 70.0, [8.0, 60.0], 0.5), (-55.0, 30.0, [-60.0, -12.0], 0.3)];
/// Their edges fade over this much (in the panel's own measure) so the mirror map has no stair steps.
const CLASSIC_SOFT: f32 = 0.03;

/// The radiance the classic studio shows along the unit direction `d`.
fn classic_radiance(d: [f32; 3]) -> [f32; 3] {
    let inside = |t: f32, [lo, hi]: [f32; 2], soft: f32| {
        let ramp = |e: f32| (e / soft + 0.5).clamp(0.0, 1.0);
        ramp(t - lo) * ramp(hi - t)
    };
    let mut l = if d[1] < 0.0 { CLASSIC_FLOOR } else { CLASSIC_WALL };
    if d[1] > 1e-3 {
        let (x, z) = (d[0] / d[1], d[2] / d[1]);
        l += CLASSIC_SOFTBOX.2 * inside(x, CLASSIC_SOFTBOX.0, CLASSIC_SOFT * 4.0) * inside(z, CLASSIC_SOFTBOX.1, CLASSIC_SOFT * 4.0);
    }
    // The map runs once round from behind the part, so the angles follow from the place in it.
    let (u, v) = uv(d);
    let (azimuth, elevation) = (360.0 - 360.0 * u, 90.0 - 180.0 * v);
    for (centre, half, el, glow) in CLASSIC_PANELS {
        let off = (azimuth - centre + 540.0).rem_euclid(360.0) - 180.0;
        l += glow * inside(off, [-half, half], CLASSIC_SOFT * 60.0) * inside(elevation, el, CLASSIC_SOFT * 60.0);
    }
    [l; 3]
}

/// The room around the part: grey at the ceiling, brighter toward the horizon, a light floor that
/// darkens straight below. Walls and ceiling are a little cool, the floor a little warm.
const CEILING: f32 = 0.16;
const HORIZON: f32 = 0.75;
const FLOOR_EDGE: f32 = 0.52;
const FLOOR_BELOW: f32 = 0.12;
const ROOM_TINT: [f32; 3] = [0.96, 0.99, 1.04];
const FLOOR_TINT: [f32; 3] = [1.02, 1.0, 0.97];
/// Scales the whole studio so a face looking up at the eye's side gets about unit light
/// ([`irradiance`] of 0.97 at (0, 1, 0.15)), and shows its assigned colour.
const STUDIO_GAIN: f32 = 0.73;

/// A rectangular light facing the part.
struct SoftBox {
    /// The direction its centre is in.
    toward: [f32; 3],
    /// Half its width and height, as tangents of the angle from its centre.
    half: [f32; 2],
    /// Its edges fade over this much to either side, in the same measure, so a highlight is soft.
    soft: f32,
    radiance: f32,
    tint: [f32; 3],
}

const WARM: [f32; 3] = [1.03, 1.0, 0.95];
const COOL: [f32; 3] = [0.95, 0.99, 1.05];

/// The large key light above on the left, a cool fill on the right, a low strip behind the part,
/// which flat faces seen from above reflect, and a narrow strip on the left that gives upright
/// curves a light band.
const SOFTBOXES: [SoftBox; 4] = [
    SoftBox { toward: [-0.55, 0.9, 0.35], half: [0.62, 0.5], soft: 0.16, radiance: 3.6, tint: WARM },
    SoftBox { toward: [0.95, 0.35, 0.1], half: [0.22, 0.75], soft: 0.1, radiance: 1.5, tint: COOL },
    SoftBox { toward: [0.1, 0.5, -1.0], half: [1.1, 0.28], soft: 0.15, radiance: 1.1, tint: COOL },
    SoftBox { toward: [-1.0, 0.1, 0.5], half: [0.12, 0.7], soft: 0.06, radiance: 1.6, tint: WARM },
];

/// 0 below `lo`, 1 above `hi`, smooth between (WGSL's `smoothstep`).
fn smoothstep(lo: f32, hi: f32, t: f32) -> f32 {
    let t = ((t - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl SoftBox {
    /// How much of its light is seen along the unit direction `d` (0 to 1).
    fn seen(&self, d: [f32; 3]) -> f32 {
        let centre = normalized(self.toward);
        let facing = dot(d, centre);
        if facing <= 1e-3 {
            return 0.0;
        }
        let across = normalized(cross([0.0, 1.0, 0.0], centre));
        let side = |axis: [f32; 3], half: f32| 1.0 - smoothstep(half - self.soft, half + self.soft, (dot(d, axis) / facing).abs());
        side(across, self.half[0]) * side(cross(centre, across), self.half[1])
    }
}

/// The radiance the studio shows along the unit direction `d` (the view's frame, see the module).
fn studio_radiance(d: [f32; 3]) -> [f32; 3] {
    let wall = HORIZON + (CEILING - HORIZON) * d[1].max(0.0).powf(0.6);
    let floor = FLOOR_EDGE + (FLOOR_BELOW - FLOOR_EDGE) * (-d[1]).max(0.0).sqrt();
    let above = smoothstep(-0.06, 0.06, d[1]);
    let lights = SOFTBOXES.each_ref().map(|b| (b.radiance * b.seen(d), b.tint));
    std::array::from_fn(|c| {
        let room = above * wall * ROOM_TINT[c] + (1.0 - above) * floor * FLOOR_TINT[c];
        STUDIO_GAIN * (room + lights.iter().map(|(l, tint)| l * tint[c]).sum::<f32>())
    })
}

/// The studio as an equirectangular map in the view's frame, each texel the mean of 2 × 2 samples.
pub(super) fn studio(light: Light) -> Equirect {
    let radiance = match light {
        Light::Studio => studio_radiance,
        Light::Classic => classic_radiance,
    };
    let fine = 2 * STUDIO_WIDTH;
    let mut rgb = Vec::with_capacity(STUDIO_WIDTH * STUDIO_WIDTH / 2);
    for y in 0..STUDIO_WIDTH / 2 {
        for x in 0..STUDIO_WIDTH {
            let seen = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| radiance(direction(2 * x + i, 2 * y + j, fine)));
            rgb.push(std::array::from_fn(|c| seen.iter().map(|l| l[c]).sum::<f32>() / 4.0));
        }
    }
    Equirect { width: STUDIO_WIDTH, rgb }
}

/// The specular mips (`SPECULAR_LEVELS`, mip 0 at `SPECULAR_WIDTH`) and the irradiance map of
/// `studio`.
pub(super) fn prefilter(studio: Equirect) -> (Vec<Equirect>, Equirect) {
    let mut pyramid = vec![studio];
    while pyramid.last().is_some_and(|e| e.width > IRRADIANCE_WIDTH) {
        if let Some(next) = pyramid.last().map(Equirect::halved) {
            pyramid.push(next);
        }
    }
    // The source a level reads: twice its width where there is one, so a lobe narrower than
    // a texel of the level still averages several.
    let source = |width: usize| {
        pyramid
            .iter()
            .rev()
            .find(|e| e.width >= 2 * width)
            .or(pyramid.first())
            .cloned()
            .unwrap_or_else(|| Equirect { width: 4, rgb: vec![[0.0; 3]; 8] })
    };
    let mut levels = Vec::new();
    for k in 0..SPECULAR_LEVELS {
        let width = specular_width(k);
        let level =
            if k == 0 { resampled(&source(width), width) } else { prefiltered(&source(width), k as f32 / (SPECULAR_LEVELS - 1) as f32, width) };
        levels.push(level);
    }
    let diffuse = irradiance(&source(IRRADIANCE_WIDTH / 2), IRRADIANCE_WIDTH);
    (levels, diffuse)
}

/// What the environment BRDF needs of one perceptual roughness, a row of its table.
pub(super) struct BrdfRow {
    a2: f32,
    lobe: Vec<HalfVector>,
}

/// The row at perceptual `roughness`, with `samples` Hammersley GGX half vectors.
pub(super) fn brdf_row(roughness: f32, samples: u32) -> BrdfRow {
    let alpha = roughness * roughness;
    let a2 = alpha * alpha;
    BrdfRow { a2, lobe: half_vectors(a2, samples) }
}

/// The split-sum environment BRDF at `nv` in `row`: the scale A and bias B on F0 (Khronos
/// glTF-IBL-Sampler `LUT`, GGX with height-correlated Smith visibility).
///
/// The table takes 16 million turns of this loop in an unoptimized build script, so it is written
/// out in plain arithmetic, without calls that only an optimizer makes free.
pub(super) fn dfg_at(nv: f32, row: &BrdfRow) -> [f32; 2] {
    // The view direction is (vx, 0, nv).
    let vx = (1.0 - nv * nv).max(0.0).sqrt();
    let a2 = row.a2;
    let rest = 1.0 - a2;
    let view = (nv * nv * rest + a2).sqrt();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for h in &row.lobe {
        let vh = vx * (h.sin * h.cos_phi) + nv * h.cos;
        let nl = 2.0 * vh * h.cos - nv;
        // Light from below the surface. Past here v·h is above zero too.
        if nl <= 0.0 {
            continue;
        }
        let nl = if nl > 1.0 { 1.0 } else { nl };
        let vh = if vh > 1.0 { 1.0 } else { vh };
        let visibility = 0.5 / (nl * view + nv * (nl * nl * rest + a2).sqrt());
        let cos = if h.cos > 1e-6 { h.cos } else { 1e-6 };
        let v_pdf = visibility * vh * nl / cos;
        let m = 1.0 - vh;
        let m2 = m * m;
        let fc = m * (m2 * m2);
        a += (1.0 - fc) * v_pdf;
        b += fc * v_pdf;
    }
    let samples = row.lobe.len() as f32;
    [4.0 * a / samples, 4.0 * b / samples]
}

/// The roughness of row `i` of the environment-BRDF table, and the n·v of its column `i`.
pub(super) fn dfg_coordinate(i: usize) -> f32 {
    (i as f32 + 0.5) / DFG_SIZE as f32
}

/// The environment-BRDF table: rows by roughness, columns by n·v ([`dfg_coordinate`]), (A, B, 0)
/// per texel.
pub(super) fn dfg() -> Vec<[f32; 3]> {
    let mut table = Vec::with_capacity(DFG_SIZE * DFG_SIZE);
    for y in 0..DFG_SIZE {
        let row = brdf_row(dfg_coordinate(y), DFG_SAMPLES);
        for x in 0..DFG_SIZE {
            let [a, b] = dfg_at(dfg_coordinate(x), &row);
            table.push([a, b, 0.0]);
        }
    }
    table
}

/// The IEEE half-float bits nearest `f` (non-negative radiance; past the largest half, the
/// largest; below the normal range, zero).
pub(super) fn half(f: f32) -> u16 {
    let f = f.clamp(0.0, 65504.0);
    let bits = f.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    let mantissa = (bits >> 13) & 0x3ff;
    let round = (bits >> 12) & 1;
    ((exp as u32) << 10 | mantissa).saturating_add(round).min(0x7bff) as u16
}

/// The texels as RGBA half floats (alpha 1), little endian as the textures take them.
pub(super) fn half_bytes(rgb: &[[f32; 3]]) -> Vec<u8> {
    rgb.iter().flat_map(|p| [p[0], p[1], p[2], 1.0]).flat_map(|c| half(c).to_le_bytes()).collect()
}
