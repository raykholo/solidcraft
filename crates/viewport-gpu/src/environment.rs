//! The studio the modeling viewport lights finished faces with: a soft grey room with a light
//! floor, a large softbox above on the left, a fill, a backdrop strip and a narrow side strip
//! (`tables::studio`), or the dark room of the classic look, drawn on the CPU and
//! prefiltered for image-based lighting (split-sum): a specular map whose mip `k` is the studio
//! seen through a GGX lobe of perceptual roughness `k / (SPECULAR_LEVELS - 1)`, and a small diffuse
//! irradiance map (cosine-weighted), plus the GGX environment-BRDF table (`dfg`) the shader weights
//! them with. A face looking up gets about unit light, upright faces less, and a metal reflects
//! soft bright panels against a darker room, so a part reads by its shading (#19994).
//!
//! The tables depend on nothing but constants, so the build computes them, once: `build.rs` runs
//! the maths in `environment/tables.rs`, and the program carries the finished texels of both lights.
//!
//! Both maps are equirectangular in the shader's frame, the view's (x right, y up, z toward the
//! eye): a direction `(x, y, z)` sits at `u = 0.5 + atan2(x, -z) / 2π`, `v = acos(y) / π`.

// Outside tests the crate takes only the sizes from it: the build script runs the maths.
#[cfg_attr(not(test), allow(dead_code))]
mod tables;

pub(crate) use tables::Light;
use tables::{DFG_SIZE, IRRADIANCE_WIDTH, SPECULAR_LEVELS, SPECULAR_WIDTH, specular_width};

/// One light's maps as `build.rs` wrote them, RGBA half floats in rows from the top: the specular
/// mips one after another, and the irradiance map.
struct Maps {
    specular: &'static [u8],
    irradiance: &'static [u8],
}

static STUDIO: Maps = Maps {
    specular: include_bytes!(concat!(env!("OUT_DIR"), "/studio_specular.bin")),
    irradiance: include_bytes!(concat!(env!("OUT_DIR"), "/studio_irradiance.bin")),
};
static CLASSIC: Maps = Maps {
    specular: include_bytes!(concat!(env!("OUT_DIR"), "/classic_specular.bin")),
    irradiance: include_bytes!(concat!(env!("OUT_DIR"), "/classic_irradiance.bin")),
};
/// The environment-BRDF table, the same in every light.
const DFG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/studio_dfg.bin"));
/// The bytes of one texel in them.
const TEXEL: usize = 8;

impl Maps {
    /// The texels of the specular map's mip `k`.
    fn specular_mip(&self, k: u32) -> &'static [u8] {
        let bytes = |k: u32| specular_width(k) * specular_width(k) / 2 * TEXEL;
        let start: usize = (0..k).map(bytes).sum();
        self.specular.get(start..start + bytes(k)).unwrap_or_default()
    }
}

impl Light {
    /// The light the switches of the shader's sky (`FrameCallback::sky`'s last number) ask for;
    /// `None` where no face is lit by a studio.
    pub fn of(switches: f32) -> Option<Light> {
        let bits = switches as u32;
        (bits & 2 != 0).then_some(if bits & 8 != 0 { Light::Classic } else { Light::Studio })
    }

    /// Its finished maps.
    fn maps(self) -> &'static Maps {
        match self {
            Light::Studio => &STUDIO,
            Light::Classic => &CLASSIC,
        }
    }
}

/// The prefiltered studio and the environment-BRDF table on the GPU, with the sampler that
/// reads them. The textures are made with the viewport (zero until written) and filled the first
/// time a queue is at hand and when the light changes ([`Environment::upload`]).
#[derive(Clone)]
pub(crate) struct Environment {
    specular_t: wgpu::Texture,
    diffuse_t: wgpu::Texture,
    dfg_t: wgpu::Texture,
    pub specular: wgpu::TextureView,
    pub diffuse: wgpu::TextureView,
    pub dfg: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    /// The [`Light`] in the maps, 0 before the first upload.
    lit: std::sync::Arc<std::sync::atomic::AtomicU8>,
}

impl Environment {
    pub fn new(device: &wgpu::Device) -> Environment {
        let texture = |label, width: usize, height: usize, mips: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let specular_t = texture("sc_studio_specular", SPECULAR_WIDTH, SPECULAR_WIDTH / 2, SPECULAR_LEVELS);
        let diffuse_t = texture("sc_studio_diffuse", IRRADIANCE_WIDTH, IRRADIANCE_WIDTH / 2, 1);
        let dfg_t = texture("sc_studio_dfg", DFG_SIZE, DFG_SIZE, 1);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sc_studio"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Environment {
            specular: specular_t.create_view(&Default::default()),
            diffuse: diffuse_t.create_view(&Default::default()),
            dfg: dfg_t.create_view(&Default::default()),
            specular_t,
            diffuse_t,
            dfg_t,
            sampler,
            lit: Default::default(),
        }
    }

    /// Write the maps of `light`, once (calls with the light they hold return at once).
    pub fn upload(&self, queue: &wgpu::Queue, light: Light) {
        let before = self.lit.swap(light as u8, std::sync::atomic::Ordering::Relaxed);
        if before == light as u8 {
            return;
        }
        let maps = light.maps();
        let write = |t: &wgpu::Texture, mip: u32, width: usize, height: usize, texels: &[u8]| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                texels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((TEXEL * width) as u32), rows_per_image: Some(height as u32) },
                wgpu::Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 },
            );
        };
        for k in 0..SPECULAR_LEVELS {
            let width = specular_width(k);
            write(&self.specular_t, k, width, width / 2, maps.specular_mip(k));
        }
        write(&self.diffuse_t, 0, IRRADIANCE_WIDTH, IRRADIANCE_WIDTH / 2, maps.irradiance);
        // The table is the same in every light.
        if before == 0 {
            write(&self.dfg_t, 0, DFG_SIZE, DFG_SIZE, DFG);
        }
    }

    /// The group-0 layout entries for the studio (bindings 3 to 6).
    pub fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 4] {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        [
            texture(3),
            texture(4),
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            texture(6),
        ]
    }

    /// The group-0 entries for the studio, matching [`Environment::layout_entries`].
    pub fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 4] {
        [
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.specular) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.diffuse) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.dfg) },
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::tables::*;
    use super::{DFG, TEXEL};

    /// The environment BRDF at one n·v and roughness.
    fn brdf(nv: f32, roughness: f32, samples: u32) -> [f32; 2] {
        dfg_at(nv, &brdf_row(roughness, samples))
    }

    /// The half floats in `bytes`.
    fn halves(bytes: &[u8]) -> Vec<u16> {
        bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect()
    }

    #[test]
    fn uv_and_direction_agree() {
        for (x, y) in [(0, 0), (17, 9), (63, 31), (32, 16)] {
            let (u, v) = uv(direction(x, y, 64));
            assert!((u * 64.0 - (x as f32 + 0.5)).abs() < 1e-3 && (v * 32.0 - (y as f32 + 0.5)).abs() < 1e-3, "{x},{y}: {u},{v}");
        }
    }

    #[test]
    fn the_view_frame_sits_where_the_module_says() {
        // Toward the eye on the seam, straight ahead in the middle, right of ahead past it, up on top.
        let close = |(u, v): (f32, f32), want: (f32, f32)| (u.rem_euclid(1.0) - want.0).abs() < 1e-4 && (v - want.1).abs() < 1e-4;
        assert!(close(uv([0.0, 0.0, 1.0]), (0.0, 0.5)));
        assert!(close(uv([0.0, 0.0, -1.0]), (0.5, 0.5)));
        assert!(close(uv([1.0, 0.0, 0.0]), (0.75, 0.5)));
        assert!(uv([0.0, 1.0, 0.0]).1.abs() < 1e-4);
    }

    #[test]
    fn the_shader_knows_the_specular_mip_count() {
        assert!(crate::view::SHADER.contains(&format!("const STUDIO_MIPS: f32 = {SPECULAR_LEVELS}.0;")));
    }

    #[test]
    fn the_shader_knows_a_model_edge_by_its_width() {
        let width = format!("{:?}", crate::view::EDGE_WIDTH);
        assert!(crate::view::SHADER.contains(&format!("const MODEL_EDGE: f32 = {width};")));
        assert!(include_str!("view/edges.rs").contains(&format!("bitcast<u32>({width})")), "the instanced edges'");
    }

    #[test]
    fn the_switches_name_the_light() {
        assert_eq!([0.0, 1.0, 8.0, 9.0].map(Light::of), [None; 4], "no face is lit by a studio");
        assert_eq!([2.0, 3.0, 6.0].map(Light::of), [Some(Light::Studio); 3]);
        assert_eq!([10.0, 11.0].map(Light::of), [Some(Light::Classic); 2]);
    }

    /// The light this studio had when it was the only one: the values its test pinned.
    #[test]
    fn the_classic_studio_keeps_its_light() {
        let (_, diffuse) = prefilter(studio(Light::Classic));
        let at = |d: [f32; 3]| diffuse.sample(normalized(d))[0];
        let up = at([0.0, 1.0, 0.0]);
        let sides = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]].map(at);
        assert!((0.9..1.1).contains(&up), "{up}");
        assert!(sides.iter().all(|s| (0.25..0.6).contains(s)), "{sides:?}");
        assert!(at([0.0, -1.0, 0.0]) < 0.4);
    }

    #[test]
    fn half_floats_round_trip_typical_radiance() {
        for (f, bits) in [(0.0f32, 0u16), (1.0, 0x3c00), (0.5, 0x3800), (2.0, 0x4000), (1e9, 0x7bff)] {
            assert_eq!(half(f), bits, "{f}");
        }
    }

    #[test]
    fn a_furnace_comes_back_white_at_every_mip_and_in_the_irradiance() {
        let (levels, diffuse) = prefilter(Equirect { width: 64, rgb: vec![[1.0; 3]; 64 * 32] });
        assert_eq!(levels.len(), SPECULAR_LEVELS as usize);
        for (k, e) in levels.iter().chain([&diffuse]).enumerate() {
            for p in &e.rgb {
                assert!(p.iter().all(|c| (c - 1.0).abs() < 0.01), "map {k}: {p:?}");
            }
        }
    }

    #[test]
    fn the_studio_lights_a_part_from_above_and_leaves_its_sides_darker() {
        // A face looking up gets about unit light, so PBR Neutral shows it in its assigned colour;
        // upright faces get at least a fifth less, the bottom least (#19994: the first room lit
        // every side alike, 0.92 to 0.98, and parts looked flat and self-lit). The key light is on
        // the left, so a box's two visible sides differ too: the left gets half as much again.
        let (_, diffuse) = prefilter(studio(Light::Studio));
        let at = |d: [f32; 3]| diffuse.sample(normalized(d))[0];
        let up = at([0.0, 1.0, 0.0]);
        let sides = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]].map(at);
        let down = at([0.0, -1.0, 0.0]);
        eprintln!("STUDIO up {up} sides {sides:?} down {down}");
        assert!((0.9..1.1).contains(&up), "{up}");
        assert!(sides.iter().all(|s| (0.25..0.8 * up).contains(s)), "{sides:?}");
        let [_, right, left] = sides;
        assert!(left > 1.5 * right, "{sides:?}");
        assert!(down < 0.4, "{down}");
    }

    #[test]
    fn a_mirror_sees_bright_panels_on_dark_walls() {
        // Metals look like metal when what they reflect has contrast: panels many times the walls.
        // An upright mirror in the iso view looks about 35° below the horizon, at the floor, which
        // stays above black so its edges still read.
        let (levels, _) = prefilter(studio(Light::Studio));
        let mirror = &levels[0].rgb;
        let (lo, hi) = mirror.iter().fold((f32::MAX, 0.0f32), |(lo, hi), p| (lo.min(p[0]), hi.max(p[0])));
        let e = (-35f32).to_radians();
        let seen: f32 =
            (0..16).map(|k| k as f32 * PI / 8.0).map(|a| levels[0].sample([e.cos() * a.sin(), e.sin(), e.cos() * a.cos()])[0]).sum::<f32>() / 16.0;
        let top = levels[0].sample([0.0, (35f32).to_radians().sin(), -(35f32).to_radians().cos()])[0];
        eprintln!("mirror from {lo} to {hi}; at -35° {seen}; a flat top reflects {top}");
        assert!(hi > 20.0 * lo, "{lo} {hi}");
        assert!(seen > 0.05, "{seen}");
    }

    #[test]
    fn the_brdf_table_matches_known_values() {
        // Mirror: Schlick's Fresnel exactly, A + B = 1.
        for nv in [0.1f32, 0.25, 0.5, 1.0] {
            let [a, b] = brdf(nv, 0.0, 64);
            assert!((a + b - 1.0).abs() < 1e-3 && (b - (1.0 - nv).powi(5)).abs() < 1e-3, "{nv}: {a} {b}");
        }
        // Roughness 1: A + B = 1 - n·v ln((1 + n·v) / n·v), height-correlated Smith's closed form.
        for nv in [0.25f32, 0.5, 1.0] {
            let [a, b] = brdf(nv, 1.0, DFG_SAMPLES);
            let want = 1.0 - nv * ((1.0 + nv) / nv).ln();
            assert!((a + b - want).abs() < 0.01, "{nv}: {} want {want}", a + b);
        }
        // Khronos glTF Sample Renderer v1.0.8 assets/images/lut_ggx.png (8-bit, its texel centres).
        for (nv, r, want) in [
            (0.5f32, 0.5f32, [0.835f32, 0.024]),
            (1.0, 0.5, [0.914, 0.0]),
            (0.5, 1.0, [0.447, 0.004]),
            (1.0, 1.0, [0.306, 0.0]),
            (0.0625, 0.75, [0.827, 0.063]),
        ] {
            let got = brdf(nv, r, DFG_SAMPLES);
            assert!((got[0] - want[0]).abs() < 0.01 && (got[1] - want[1]).abs() < 0.01, "({nv}, {r}): {got:?} want {want:?}");
        }
        assert!(dfg().iter().all(|p| p.iter().all(|c| c.is_finite() && *c >= 0.0) && p[0] + p[1] <= 1.001));
    }

    #[test]
    fn the_studio_prefilters_to_finite_levels() {
        let (levels, diffuse) = prefilter(studio(Light::Studio));
        assert_eq!(levels.first().map(|l| l.width), Some(SPECULAR_WIDTH));
        assert!(levels.iter().chain([&diffuse]).all(|l| l.rgb.iter().flatten().all(|c| c.is_finite() && *c >= 0.0)));
    }

    #[test]
    fn the_included_tables_are_the_computed_ones() {
        let specular: usize = (0..SPECULAR_LEVELS).map(|k| specular_width(k) * specular_width(k) / 2 * TEXEL).sum();
        assert_eq!(DFG.len(), DFG_SIZE * DFG_SIZE * TEXEL);

        // A few texels of each, spread over it. The build may use another maths library than this
        // test (a cross build), so a value may round to the half float beside.
        let same = |what: &str, included: &[u8], computed: &[[f32; 3]]| {
            assert_eq!(included.len(), computed.len() * TEXEL, "{what}");
            for i in (0..9).map(|n| n * (computed.len() - 1) / 8) {
                let (got, want) = (halves(&included[i * TEXEL..(i + 1) * TEXEL]), halves(&half_bytes(&computed[i..=i])));
                assert!(got.iter().zip(&want).all(|(g, w)| g.abs_diff(*w) <= 1), "{what}, texel {i}: {got:x?} want {want:x?}");
            }
        };
        for light in [Light::Studio, Light::Classic] {
            let maps = light.maps();
            assert_eq!(maps.specular.len(), specular, "{light:?}");
            assert_eq!(maps.irradiance.len(), IRRADIANCE_WIDTH * IRRADIANCE_WIDTH / 2 * TEXEL, "{light:?}");
            let (levels, diffuse) = prefilter(studio(light));
            for (k, level) in (0..SPECULAR_LEVELS).zip(&levels) {
                same(&format!("{light:?} specular mip {k}"), maps.specular_mip(k), &level.rgb);
            }
            same(&format!("{light:?} irradiance"), maps.irradiance, &diffuse.rgb);
        }
        same("brdf", DFG, &dfg());
    }

    #[test]
    fn the_included_tables_hold_only_finite_values() {
        // A half float whose exponent bits are all set is infinite or not a number.
        let maps = [Light::Studio, Light::Classic].map(Light::maps);
        let lights = maps.iter().flat_map(|maps| [("specular", maps.specular), ("irradiance", maps.irradiance)]);
        for (what, bytes) in lights.chain([("brdf", DFG)]) {
            assert!(!bytes.is_empty() && halves(bytes).iter().all(|h| h & 0x7c00 != 0x7c00), "{what}");
        }
    }
}
