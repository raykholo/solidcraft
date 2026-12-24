//! One cell of the cat's drawing in its coat, painted without a graphics card, for the simple cat
//! ([`crate::cat_simple`]). It is `vendor/solidcat/src/coat.wgsl` in Rust, function by function and
//! under the same names, so both cats wear the same coat, size, and breed: a change there belongs
//! here too. Positions are pixels of the cell where the shader has fractions of it.
//!
//! A cell is painted a little each frame ([`Painting::advance`]): the work is counted, not timed,
//! because browsers round their clocks.

use std::f32::consts::PI;
use std::sync::{Arc, OnceLock};

use cad_geom::det::DetMath as _;
use egui::Color32;

use crate::cat_pictures::{CELL, Sheet};

const WIDTH: usize = CELL[0];
const HEIGHT: usize = CELL[1];
/// The ground line in the cell, in its pixels (`GROUND * 1.5`).
const FLOOR: f32 = 156.0;
const INK: [f32; 3] = [0.29, 0.15, 0.08];
/// The Persian's first head, the packed fur under the walk, and the table of heads in the mask.
const PERSIAN_HEAD: usize = 207;
const FUR_CELLS: usize = 211;
const HEAD_TABLE: usize = 215;
/// The ball of yarn, which wears no coat.
const YARN_CELLS: std::ops::Range<usize> = crate::cat_yarn::PICTURES.0..crate::cat_yarn::PICTURES.0 + crate::cat_yarn::PICTURES.1;
/// What reading the drawing between its pixels costs, in reads of the mask.
const SAMPLE_COST: u32 = 6;
const WARP_COST: u32 = 8;
const PIXEL_COST: u32 = 12;

type Point = [f32; 2];
/// Red, green, blue, and alpha, as the shader computes with them.
type Paint = [f32; 4];

/// The two per-cell tables the shader was built with: the body's box, and the Persian's head.
fn tables() -> &'static [Vec<u32>; 2] {
    static TABLES: OnceLock<[Vec<u32>; 2]> = OnceLock::new();
    TABLES.get_or_init(|| {
        let text = include_str!("../../../vendor/solidcat/src/chonk-bounds.wgsl");
        ["CHONK_BOUNDS = array<u32, 211>(", "PERSIAN_HEADS = array<u32, 211>("].map(|name| {
            let numbers = text.split_once(name).and_then(|(_, rest)| rest.split_once(')')).map_or("", |(numbers, _)| numbers);
            numbers.split(',').filter_map(|number| number.trim().parse().ok()).collect()
        })
    })
}

/// The screen values as light, as the graphics card reads the drawing.
fn linear() -> &'static [f32; 256] {
    static LINEAR: OnceLock<[f32; 256]> = OnceLock::new();
    LINEAR.get_or_init(|| {
        std::array::from_fn(|value| {
            let c = value as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).det_powf(2.4) }
        })
    })
}

/// Steps in the table [`encode`] reads. The curve is steepest in the dark, and even there a step is
/// less than one screen value.
const ENCODED: usize = 4096;

/// `sc_encode`: light (0 to 1) as a screen value. From a table, because every pixel needs three, and
/// the root takes longer than all the rest of a plain coat's pixel.
fn encode(c: f32) -> f32 {
    static SCREEN: OnceLock<Vec<f32>> = OnceLock::new();
    let screen = SCREEN.get_or_init(|| {
        let exact = |c: f32| if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.det_powf(1.0 / 2.4) - 0.055 };
        (0..=ENCODED).map(|step| exact(step as f32 / ENCODED as f32)).collect()
    });
    let at = c.clamp(0.0, 1.0) * ENCODED as f32;
    let step = (at as usize).min(ENCODED - 1);
    match screen.get(step..step + 2) {
        Some(&[from, to]) => mix(from, to, at - step as f32),
        _ => c,
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn length(d: Point) -> f32 {
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

fn over(upper: Paint, under: Paint) -> Paint {
    let rest = under[3] * (1.0 - upper[3]);
    let alpha = upper[3] + rest;
    let mixed = |i: usize| (upper[i] * upper[3] + under[i] * rest) / alpha.max(0.001);
    [mixed(0), mixed(1), mixed(2), alpha]
}

fn inked(alpha: f32) -> Paint {
    [INK[0], INK[1], INK[2], alpha]
}

/// Which part of the cat a pixel of the mask belongs to: 0 head, 1 body, 2 legs, 3 tail.
fn region_of(mask: [u8; 4]) -> u8 {
    mask[1] & 3
}

/// The drawing, its mask, and the coat to paint it in.
pub(crate) struct Look {
    palette: [[f32; 4]; 16],
    atlas: Arc<Sheet>,
    /// Not needed for the cat as it was drawn.
    mask: Option<Arc<Sheet>>,
}

/// Whether the cat in `palette` is the cat as it was drawn: its cells are the drawing's own.
pub(crate) fn as_drawn(palette: &[[f32; 4]; 16]) -> bool {
    palette[14][1] == 1.0 && !warped(palette) && palette[15][1] == 0.0
}

/// Whether the cat is leaner or rounder than it was drawn.
fn warped(palette: &[[f32; 4]; 16]) -> bool {
    palette[15][2] != 0.0 && palette[15][0] != 0.3
}

impl Look {
    /// `None` when this coat needs the mask, and it isn't given.
    pub(crate) fn new(palette: [[f32; 4]; 16], atlas: Arc<Sheet>, mask: Option<Arc<Sheet>>) -> Option<Self> {
        (mask.is_some() || as_drawn(&palette)).then_some(Self { palette, atlas, mask })
    }

    pub(crate) fn palette(&self) -> &[[f32; 4]; 16] {
        &self.palette
    }
}

/// A painted cell: its picture, and the part of it the cat fills, in fractions of the cell.
pub(crate) struct Painted {
    pub(crate) image: egui::ColorImage,
    pub(crate) cat: egui::Rect,
}

/// A cell on its way.
pub(crate) struct Painting {
    pub(crate) cell: usize,
    pixels: Vec<Color32>,
    /// The next row to look over, then the next pixel to paint.
    scanned: usize,
    next: usize,
    /// The columns and rows that can have paint: left, top, right, bottom, the last two past the end.
    reach: [usize; 4],
    /// How many painted pixels of the mask are above and left of each corner, a row at a time.
    painted: Vec<u16>,
    regions: Vec<u8>,
    solid: Vec<u8>,
    cat: [usize; 4],
    spent: u32,
}

const UNKNOWN: u8 = 255;

impl Painting {
    pub(crate) fn new(cell: usize) -> Self {
        Self {
            cell,
            pixels: vec![Color32::TRANSPARENT; WIDTH * HEIGHT],
            scanned: 0,
            next: 0,
            reach: [WIDTH, HEIGHT, 0, 0],
            painted: vec![0; (WIDTH + 1) * (HEIGHT + 1)],
            regions: vec![UNKNOWN; WIDTH * HEIGHT],
            solid: vec![UNKNOWN; WIDTH * HEIGHT],
            cat: [WIDTH, HEIGHT, 0, 0],
            spent: 0,
        }
    }

    /// Paints on for `work` reads of the drawing, and a little over. `true` when the cell is done.
    pub(crate) fn advance(&mut self, look: &Look, work: u32) -> bool {
        self.spent = 0;
        while self.scanned < HEIGHT {
            if self.spent >= work {
                return false;
            }
            self.scan(look);
        }
        let plain = as_drawn(&look.palette) || YARN_CELLS.contains(&self.cell);
        let [left, top, right, bottom] = self.reach;
        while self.next < WIDTH * HEIGHT {
            if self.spent >= work {
                return false;
            }
            let (x, y) = (self.next % WIDTH, self.next / WIDTH);
            self.next += 1;
            if y < top || x >= right {
                // On to the next row.
                self.next = (y + 1) * WIDTH;
                continue;
            }
            if y >= bottom {
                self.next = WIDTH * HEIGHT;
                break;
            }
            if x < left {
                self.next = y * WIDTH + left;
                continue;
            }
            let color = if plain {
                self.spent += 1;
                let [r, g, b, a] = look.atlas.texel(self.cell, x, y);
                Color32::from_rgba_unmultiplied(r, g, b, a)
            } else {
                self.spent += PIXEL_COST;
                shown(Brush { look, painting: &mut *self }.coat_sample([x as f32 + 0.5, y as f32 + 0.5]))
            };
            if color.a() >= 64 {
                let [l, t, r, b] = self.cat;
                self.cat = [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)];
            }
            if let Some(pixel) = self.pixels.get_mut(y * WIDTH + x) {
                *pixel = color;
            }
        }
        true
    }

    /// Looks over one row of the drawing: where there is anything, and how much of it is painted.
    fn scan(&mut self, look: &Look) {
        let y = self.scanned;
        self.scanned += 1;
        self.spent += WIDTH as u32;
        let mut in_row = 0;
        for x in 0..WIDTH {
            let mask = look.mask.as_ref().map_or([0; 4], |mask| mask.texel(self.cell, x, y));
            in_row += u16::from(mask[0] > 0);
            let above = self.painted.get(y * (WIDTH + 1) + x + 1).copied().unwrap_or(0);
            if let Some(count) = self.painted.get_mut((y + 1) * (WIDTH + 1) + x + 1) {
                *count = above + in_row;
            }
            if mask != [0; 4] || look.atlas.texel(self.cell, x, y)[3] > 0 {
                // A round cat and a Persian's fur and head reach past the drawing.
                let room = if look.palette[15][1] == 1.0 {
                    64
                } else if warped(&look.palette) {
                    24
                } else {
                    0
                };
                let [l, t, r, b] = self.reach;
                self.reach = [
                    l.min(x.saturating_sub(room)),
                    t.min(y.saturating_sub(room)),
                    r.max((x + 1 + room).min(WIDTH)),
                    b.max((y + 1 + room).min(HEIGHT)),
                ];
            }
        }
    }

    pub(crate) fn finish(self) -> Painted {
        let [left, top, right, bottom] = self.cat;
        let at = |x: usize, y: usize| egui::pos2(x as f32 / WIDTH as f32, y as f32 / HEIGHT as f32);
        let cat = if left < right { egui::Rect::from_min_max(at(left, top), at(right, bottom)) } else { egui::Rect::NOTHING };
        Painted { image: egui::ColorImage::new(CELL, self.pixels), cat }
    }
}

/// The color as the overlay's fragment stage stores it: a screen value, times its alpha.
fn shown(c: Paint) -> Color32 {
    let alpha = c[3].clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return Color32::TRANSPARENT;
    }
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let channel = |i: usize| byte(encode((c[i].clamp(0.0, 1.0) / alpha).min(1.0)) * alpha);
    Color32::from_rgba_premultiplied(channel(0), channel(1), channel(2), byte(alpha))
}

/// The color of the thread behind the ball of yarn, as `yarn_overlay` has it.
pub(crate) fn thread() -> Color32 {
    shown([0.69, 0.38, 0.74, 1.0])
}

/// The functions of `coat.wgsl` over one cell.
struct Brush<'a> {
    look: &'a Look,
    painting: &'a mut Painting,
}

/// The pixel a point is in, as `sc_mask_load` finds it.
fn pixel(p: Point) -> (usize, usize) {
    (p[0].clamp(0.5, WIDTH as f32 - 0.5) as usize, p[1].clamp(0.5, HEIGHT as f32 - 0.5) as usize)
}

impl Brush<'_> {
    fn cell(&self) -> usize {
        self.painting.cell
    }

    fn chonk(&self) -> f32 {
        self.look.palette[15][0]
    }

    fn persian_coat(&self) -> bool {
        self.look.palette[15][1] == 1.0
    }

    fn mask_texel(&mut self, cell: usize, x: usize, y: usize) -> [u8; 4] {
        self.painting.spent += 1;
        self.look.mask.as_ref().map_or([0; 4], |mask| mask.texel(cell, x, y))
    }

    fn mask_at(&mut self, cell: usize, p: Point) -> [u8; 4] {
        let (x, y) = pixel(p);
        self.mask_texel(cell, x, y)
    }

    /// `sc_atlas_sample`: the drawing between its pixels, as light, times its alpha.
    fn atlas(&mut self, cell: usize, p: Point) -> Paint {
        self.painting.spent += SAMPLE_COST;
        let x = p[0].clamp(0.5, WIDTH as f32 - 0.5) - 0.5;
        let y = p[1].clamp(0.5, HEIGHT as f32 - 0.5) - 0.5;
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        let (left, top) = (left as usize, top as usize);
        let linear = linear();
        let mut sum = [0.0; 4];
        for (dx, dy, weight) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
            if weight <= 0.0 {
                continue;
            }
            let [r, g, b, a] = self.look.atlas.texel(cell, (left + dx).min(WIDTH - 1), (top + dy).min(HEIGHT - 1));
            for (slot, value) in sum.iter_mut().zip([linear[usize::from(r)], linear[usize::from(g)], linear[usize::from(b)], f32::from(a) / 255.0]) {
                *slot += value * weight;
            }
        }
        let [r, g, b, a] = sum;
        [r * a, g * a, b * a, a]
    }

    fn coat(&mut self, c: Paint, cell: usize, p: Point) -> Paint {
        if self.look.palette[14][1] == 1.0 {
            return c;
        }
        let raw = self.mask_at(cell, p);
        let palette = &self.look.palette;
        let part = usize::from(raw[0] & 15);
        let region = region_of(raw);
        if part == 0 || part > 8 {
            return c;
        }
        let drawn = match part {
            2 => [0.7608, 0.3725, 0.1333],
            3 | 4 => [1.0, 0.9647, 0.9176],
            6 => [0.5608, 0.8157, 0.4157],
            8 => [0.949, 0.6392, 0.6392],
            _ => [0.9529, 0.6275, 0.3216],
        };
        let mut paint = palette[part - 1];
        if paint[3] == 0.0 {
            paint = palette[0];
        }
        let local = [f32::from(raw[2]) / 255.0, f32::from(raw[3]) / 255.0];
        if region == 3 && local[0] > 0.85 && palette[6][3] > 0.0 {
            paint = palette[6];
        }
        let furred = part <= 5 || part == 7;
        if furred {
            for i in 0..3 {
                let (ink, mark) = (palette[8 + i], palette[11 + i]);
                if ink[3] > 0.0 && mark[3] as u32 % 4 == u32::from(region) {
                    let away = if mark[3] >= 4.0 { (local[0] - mark[0]).abs() } else { length([local[0] - mark[0], local[1] - mark[1]]) };
                    let t = 1.0 - smoothstep(mark[2] * 0.4, mark[2] * 0.5, away);
                    paint = [mix(paint[0], ink[0], t), mix(paint[1], ink[1], t), mix(paint[2], ink[2], t), 1.0];
                }
            }
        }
        // A bounded highlight range keeps both black and white fur modelled.
        if palette[1][3] == 0.0 && furred {
            let mut light = f32::from(raw[1] >> 2) / 63.0;
            if palette[15][1] == 1.0 {
                light = mix(1.0, light.max(0.75), 0.35);
            }
            return [paint[0] * light, paint[1] * light, paint[2] * light, c[3]];
        }
        let brightness = |c: &[f32]| c.iter().zip([0.2126, 0.7152, 0.0722]).map(|(c, w)| c * w).sum::<f32>();
        let shade = brightness(&c[..3]) / brightness(&drawn).max(0.001);
        let toned = |i: usize| ((paint[i] * 0.88 + 0.025) * shade).clamp(0.008, 0.98);
        [toned(0), toned(1), toned(2), c[3]]
    }

    fn chonk_uv(&mut self, p: Point) -> Point {
        let [amount, breed, size, _] = self.look.palette[15];
        let amount = if amount == 0.0 && size == 0.0 { 0.3 } else { amount.clamp(0.0, 1.0) };
        if amount == 0.3 {
            return p;
        }
        self.painting.spent += WARP_COST;
        let packed = tables()[0].get(self.cell()).copied().unwrap_or(0);
        let [left, top, right, bottom] = packed.to_le_bytes().map(f32::from);
        if right <= left {
            return p;
        }
        let st = (amount - 0.3) / if amount > 0.3 { 0.7 } else { 0.3 };
        let center = (left + right) * 0.5;
        let girth = 1.0 + st * 0.20 * (p[0] / WIDTH as f32 * PI).det_sin();
        let x = (p[0] - center) / girth + center;
        // Zero displacement at the back; a smooth belly arc joins chest and hips.
        let arc = (((x - left) / (right - left)).clamp(0.0, 1.0) * PI).det_sin();
        let belly = (bottom + if breed == 1.0 { 8.0 } else { 0.0 }).min(FLOOR - 1.0);
        let sag = st.max(0.0) * (FLOOR - 4.0 - belly).clamp(0.0, 19.0);
        let sunk = belly + sag * arc * arc;
        let y = if p[1] < sunk {
            top + (p[1] - top) * (belly - top) / (sunk - top).max(1.0)
        } else {
            belly + (p[1] - sunk) * (FLOOR - belly) / (FLOOR - sunk).max(1.0)
        };
        [x, y]
    }

    /// Folds the Scottish Fold's ears; every other breed is as drawn.
    fn breed_uv(&mut self, p: Point) -> Point {
        let [amount, breed, size, _] = self.look.palette[15];
        if (amount == 0.0 && size == 0.0) || breed != 2.0 {
            return p;
        }
        let [x, y, turn, scale] = self.mask_texel(HEAD_TABLE, self.cell(), 0);
        if scale == 0 {
            return p;
        }
        self.painting.spent += WARP_COST;
        let turn = f32::from(turn) * 0.024_543_69;
        let k = [turn.det_cos(), turn.det_sin()];
        let scale = f32::from(scale) / 64.0;
        let d = [(p[0] - f32::from(x)) / scale, (p[1] - f32::from(y)) / scale];
        let q = [d[0] * k[0] + d[1] * k[1], d[1] * k[0] - d[0] * k[1]];
        if q[0].abs() < 25.0 && q[1] < -6.0 && q[1] > -40.0 {
            let up = (q[1] + 6.0) * 1.5 * scale;
            return [p[0] - k[1] * up, p[1] + k[0] * up];
        }
        p
    }

    /// The part a pixel belongs to, its outline included; 4 for none.
    fn art_region(&mut self, p: Point) -> u8 {
        let (x, y) = pixel(p);
        let slot = y * WIDTH + x;
        if let Some(known) = self.painting.regions.get(slot).copied().filter(|known| *known != UNKNOWN) {
            return known;
        }
        let found = self.find_region(x, y);
        if let Some(region) = self.painting.regions.get_mut(slot) {
            *region = found;
        }
        found
    }

    fn find_region(&mut self, x: usize, y: usize) -> u8 {
        let cell = self.cell();
        let mask = self.mask_texel(cell, x, y);
        if mask[0] > 0 {
            return region_of(mask);
        }
        if mask[1] & 4 != 0 {
            return mask[1] >> 3 & 3;
        }
        // Anything painted within four pixels? Mostly not, and then there is nothing to look for.
        let (left, top) = (x.saturating_sub(4), y.saturating_sub(4));
        let (right, bottom) = ((x + 5).min(WIDTH), (y + 5).min(HEIGHT));
        let count = |x: usize, y: usize| u32::from(self.painting.painted.get(y * (WIDTH + 1) + x).copied().unwrap_or(0));
        if count(right, bottom) + count(left, top) == count(left, bottom) + count(right, top) {
            return 4;
        }
        let (mut region, mut best) = (4, 17);
        for row in top..bottom {
            for column in left..right {
                let away = column.abs_diff(x).pow(2) + row.abs_diff(y).pow(2);
                if away >= best {
                    continue;
                }
                let near = self.mask_texel(cell, column, row);
                if near[0] > 0 {
                    (region, best) = (region_of(near), away);
                }
            }
        }
        region
    }

    /// Where the body in the drawing is that shows here; `None` where nothing of it does.
    fn body_source(&mut self, p: Point) -> Option<Point> {
        let cell = self.cell();
        let grown = self.chonk_uv(p);
        let region = self.art_region(grown);
        // Persian body and plume share one warp so their join stays closed.
        let lean = self.chonk() < 0.3 || self.persian_coat();
        if region == 1 || (lean && region == 3) {
            return Some(grown);
        }
        if region == 2 {
            if self.chonk() < 0.3 && self.art_region(p) == 1 {
                return Some(p);
            }
            // The mask says where the body goes on beneath the legs.
            let below = self.mask_at(cell, grown);
            if below[0] > 15 || (below[0] == 0 && below[1] > 127) {
                for up in 1..48 {
                    let q = [grown[0], grown[1] - up as f32];
                    let mask = self.mask_at(cell, q);
                    if mask[0] > 0 && region_of(mask) == 1 {
                        return Some([q[0], q[1] - 3.0]);
                    }
                }
            }
            return None;
        }
        let here = self.art_region(p);
        (!(region != 0 && (here == 1 || (lean && here == 3)))).then_some(p)
    }

    /// Whether the body leaves this point open, so an outline goes beside it.
    fn open(&mut self, p: Point, on_grid: bool) -> bool {
        let slot = (on_grid && p[0] > 0.0 && p[1] > 0.0 && p[0] < WIDTH as f32 && p[1] < HEIGHT as f32).then(|| {
            let (x, y) = pixel(p);
            y * WIDTH + x
        });
        if let Some(known) = slot.and_then(|slot| self.painting.solid.get(slot)).copied().filter(|known| *known != UNKNOWN) {
            return known == 0;
        }
        // Where the Persian's fur goes on, it closes the outline itself.
        let closed_by_fur = self.persian_coat() && {
            let fur = self.fur(p);
            fur[0] == 0 && fur[2] > 80
        };
        let open = !closed_by_fur && {
            let cell = self.cell();
            match self.body_source(p) {
                Some(source) => self.atlas(cell, source)[3] < 0.5,
                None => true,
            }
        };
        if let Some(solid) = slot.and_then(|slot| self.painting.solid.get_mut(slot)) {
            *solid = u8::from(!open);
        }
        open
    }

    fn coat_sample(&mut self, p: Point) -> Paint {
        let cell = self.cell();
        let orig = self.breed_uv(p);
        let warp = warped(&self.look.palette);
        let source = if warp { self.body_source(orig) } else { Some(orig) };
        let mut c = [0.0; 4];
        if let Some(source) = source {
            c = self.atlas(cell, source);
            c = self.coat(c, cell, source);
        }
        if warp {
            if let Some(source) = source
                && region_of(self.mask_at(cell, source)) == 1
            {
                let around = (-1_i32..=1).flat_map(|j| (-1_i32..=1).map(move |i| [i as f32 * 2.0, j as f32 * 2.0]));
                for [dx, dy] in around {
                    if self.open([orig[0] + dx, orig[1] + dy], orig == p) {
                        c = inked(c[3]);
                        break;
                    }
                }
            }
            // Near legs lie over the body; far legs and the baked leg outline lie behind it.
            let mask = self.mask_at(cell, orig);
            let mut leg = inked(f32::from(mask[3]) / 255.0);
            if self.chonk() < 0.3 && region_of(mask) != 2 {
                leg[3] = 0.0;
            }
            let mut near = false;
            if mask[0] > 0 {
                leg[3] = 0.0;
                if region_of(mask) == 2 {
                    let drawn = self.atlas(cell, orig);
                    leg = self.coat(drawn, cell, orig);
                    near = drawn[0] > 0.79;
                }
            }
            c = if near { over(leg, c) } else { over(c, leg) };
        }
        if self.look.palette[15][2] == 0.0 || !self.persian_coat() { c } else { self.persian(c, p) }
    }

    /// The Persian's fur at a point, in the mask's own bytes.
    fn fur(&mut self, p: Point) -> [u8; 4] {
        let cell = self.cell();
        let uv = self.chonk_uv(p);
        let mask = self.mask_at(cell, uv);
        let on_leg = mask[0] > 0 && region_of(mask) == 2;
        let (x, y) = (uv[0].clamp(0.0, WIDTH as f32 - 1.0) as usize, uv[1].clamp(0.0, HEIGHT as f32 - 1.0) as usize);
        if cell < 24 && y >= 55 {
            // The fur under the walking legs, packed four pixels to one.
            let index = (cell * 110 + y - 55) * WIDTH + x;
            let bytes = WIDTH * HEIGHT * 4;
            let at = index % bytes / 4;
            let field = self.mask_texel(FUR_CELLS + index / bytes, at % WIDTH, at / WIDTH)[index % 4];
            if field > 0 || on_leg {
                return [0, 1, field, 0];
            }
        }
        if cell >= 24 && on_leg {
            return self.mask_at(cell, p);
        }
        mask
    }

    /// The Persian: fur standing off the body and tail, then the frontal head and ruff from their
    /// own cells in place of the house head.
    fn persian(&mut self, c: Paint, p: Point) -> Paint {
        let cell = self.cell();
        let leg = self.art_region(p) == 2;
        let fur = self.fur(p);
        let mut out = c;
        let mask = self.mask_at(cell, p);
        let walking = cell < 24;
        let grown = self.chonk_uv(p);
        let under = self.mask_at(cell, grown);
        if walking && p[1] >= 55.0 && (under[0] == 0 || region_of(under) == 2) {
            out = [0.0; 4];
        }
        let head = tables()[1].get(cell).copied().unwrap_or(0);
        let d = [p[0] - (head & 255) as f32, p[1] - (head >> 8 & 255) as f32];
        let turn = (head >> 16 & 63) as f32 * 0.098_174_8;
        let k = if head == 0 { [1.0, 0.0] } else { [turn.det_cos(), turn.det_sin()] };
        self.painting.spent += WARP_COST;
        let scale = 128.0 / (head >> 22 & 255).max(1) as f32;
        let q = [(d[0] * k[0] + d[1] * k[1]) * scale, (d[1] * k[0] - d[0] * k[1]) * scale];
        // Clear the house head, its ears and whiskers; the fur edge then closes the outline.
        if !leg && head != 0 && (fur[0] == 0 || region_of(fur) == 0) && length([q[0] - 1.0, q[1] + 9.0]) < 40.0 {
            out = [0.0; 4];
        }
        if fur[0] == 0 && fur[2] > 0 {
            let edge = 3.0 - f32::from(fur[2]) / 32.0;
            let dark = (edge + 1.5).clamp(0.0, 1.0);
            let base = self.look.palette[0];
            let tone = |i: usize| mix(base[i] * 0.95, INK[i], dark);
            let hair = [tone(0), tone(1), tone(2), (1.5 - edge).clamp(0.0, 1.0)];
            // Behind a leg, over everything else.
            out = if !walking && leg { over(out, hair) } else { over(hair, out) };
        }
        if walking {
            if mask[0] > 0 && region_of(mask) == 2 {
                let drawn = self.atlas(cell, p);
                out = over(self.coat(drawn, cell, p), out);
            }
            if mask[0] == 0 && mask[3] > 0 {
                out = over(inked(f32::from(mask[3]) / 255.0), out);
            }
        }
        if head == 0 {
            return out;
        }
        let q = [q[0] + 127.5, q[1] + 55.2];
        if q[0] < 0.0 || q[1] < 0.0 || q[0] > WIDTH as f32 || q[1] > HEIGHT as f32 {
            return out;
        }
        let face = PERSIAN_HEAD + (head >> 30) as usize;
        let drawn = self.atlas(face, q);
        over(self.coat(drawn, face, q), out)
    }
}

#[cfg(test)]
#[path = "cat_paint_tests.rs"]
mod tests;
