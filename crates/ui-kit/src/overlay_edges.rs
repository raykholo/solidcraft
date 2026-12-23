//! Where the host's panels, floating bars, open menus, and the view gizmo are, for a plugin's view
//! overlay (`shaders@0.3`, `docs/plugin-shaders.md`, "Edges"), and the thin band of the overlay
//! drawn just after each of them.
//!
//! Each surface that is one of those calls [`record`] right after it is painted. While an overlay
//! is chosen ([`enable`]) the call keeps the outline, its kind, and the layer it is painted on, and,
//! once the overlay has a picture ([`Band`]), paints that picture again into the same layer,
//! clipped to four strips ([`strips`]): the 2-point frame inside the outline and the band up to
//! 24 points outside it, never the inside. Layers painted later still cover it. With no overlay
//! chosen nothing is kept and nothing is painted.
//!
//! The list the overlay reads ([`edges`]) is the previous frame's, topmost first.

use egui::{Context, Id, LayerId, Rect, TextureId, pos2};

/// The most outlines an overlay is told about.
pub const MAX_LISTED: usize = 16;
/// How far outside an outline the overlay may draw, in points.
pub const BAND: f32 = 24.0;
/// How far inside an outline the overlay may draw, in points: the frame.
pub const FRAME: f32 = 2.0;
/// A panel, bar, or menu that lies further than this from the view is not listed, in points.
pub const NEAR: f32 = 24.0;

/// What a listed outline is (the `kind` of `ScEdge`).
pub mod kinds {
    /// A docked panel.
    pub const PANEL: u32 = 0;
    /// A floating bar.
    pub const BAR: u32 = 1;
    /// An open menu: a menu-bar menu, a submenu, or a context menu.
    pub const MENU: u32 = 2;
    /// The view gizmo: the orientation axes and the buttons above them.
    pub const GIZMO: u32 = 3;
    /// The host Save toolbar button.
    pub const SAVE: u32 = 4;
}

/// Outlines kept per frame, so one frame with a great many panels stays bounded.
const MAX_RECORDED: usize = 256;

/// The overlay's picture of the view: `texture` covers `view` (in points, on screen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub texture: TextureId,
    pub view: Rect,
}

/// One panel, bar, menu, or gizmo, as painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub rect: Rect,
    pub kind: u32,
    pub layer: LayerId,
}

#[derive(Clone, Default)]
struct Ledger {
    /// The last frame an overlay was chosen in.
    enabled: Option<u64>,
    /// The overlay's picture and the frame it was made in.
    band: Option<(Band, u64)>,
    frame: u64,
    pass: u64,
    current: Vec<Edge>,
    /// The frame before `frame`'s list, and the frame it was recorded in.
    previous: Vec<Edge>,
    previous_frame: u64,
}

/// The ledger's id. Take it before `ctx.data`/`ctx.data_mut`: it reads the context, which is
/// locked inside them (a call from within deadlocks).
fn key(ctx: &Context) -> Id {
    Id::unique(("solidcraft_overlay_edges", ctx.viewport_id()))
}

fn recent(seen: u64, frame: u64) -> bool {
    seen.saturating_add(1) >= frame
}

/// Called every frame by the overlay while one is chosen: outlines are kept from now on, and, when
/// `band` is given, drawn again after each surface. Both lapse a frame after the last call.
pub fn enable(ctx: &Context, band: Option<Band>) {
    let frame = ctx.cumulative_frame_nr();
    let id = key(ctx);
    ctx.data_mut(|data| {
        let ledger = data.get_temp_mut_or_default::<Ledger>(id);
        ledger.enabled = Some(frame);
        match band {
            Some(band) => ledger.band = Some((band, frame)),
            None => ledger.band = ledger.band.filter(|(_, seen)| recent(*seen, frame)),
        }
    });
}

/// Records a surface just painted on `layer`, and paints the overlay's band after it. Does nothing
/// unless an overlay is chosen.
pub fn record(ctx: &Context, layer: LayerId, rect: Rect, kind: u32) {
    if !rect.is_positive() || !rect.is_finite() {
        return;
    }
    let frame = ctx.cumulative_frame_nr();
    let pass = ctx.cumulative_pass_nr();
    let id = key(ctx);
    let band = ctx.data_mut(|data| {
        let ledger = data.get_temp_mut_or_default::<Ledger>(id);
        if !ledger.enabled.is_some_and(|seen| recent(seen, frame)) {
            return None;
        }
        if ledger.frame != frame {
            ledger.previous = std::mem::take(&mut ledger.current);
            ledger.previous_frame = ledger.frame;
            ledger.frame = frame;
            ledger.pass = pass;
        } else if ledger.pass != pass {
            // A later pass of the same frame replaces an earlier, discarded one.
            ledger.current.clear();
            ledger.pass = pass;
        }
        let edge = Edge { rect, kind, layer };
        if ledger.current.len() < MAX_RECORDED && !ledger.current.contains(&edge) {
            ledger.current.push(edge);
        }
        ledger.band.filter(|(_, seen)| recent(*seen, frame)).map(|(band, _)| band)
    });
    let Some(band) = band else { return };
    let painter = ctx.layer_painter(layer);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    for strip in strips(rect, band.view) {
        painter.with_clip_rect(strip).image(band.texture, band.view, uv, solidcraft_theme::Tokens::get().texture_tint);
    }
}

/// The outlines painted in the last frame, topmost first.
pub fn edges(ctx: &Context) -> Vec<Edge> {
    let frame = ctx.cumulative_frame_nr();
    let id = key(ctx);
    let mut found = ctx
        .data(|data| {
            let ledger = data.get_temp::<Ledger>(id)?;
            if !ledger.enabled.is_some_and(|seen| recent(seen, frame)) {
                return None;
            }
            // Later in this frame the ledger already holds this frame's; the last whole one is then
            // the previous. Either way it must be the frame just before this one: a frame that painted
            // none leaves nothing behind.
            let (list, seen) = if ledger.frame == frame { (&ledger.previous, ledger.previous_frame) } else { (&ledger.current, ledger.frame) };
            (frame > 0 && seen + 1 == frame).then(|| list.clone())
        })
        .unwrap_or_default();
    let order: Vec<LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
    let rank = |layer: &LayerId| order.iter().position(|other| other == layer).map_or(0, |at| at + 1);
    // Later painted is higher within a layer, and a higher layer is above all of a lower one.
    let mut ranked: Vec<(usize, usize, Edge)> = found.drain(..).enumerate().map(|(index, edge)| (rank(&edge.layer), index, edge)).collect();
    ranked.sort_by_key(|entry| std::cmp::Reverse((entry.0, entry.1)));
    ranked.into_iter().map(|(_, _, edge)| edge).collect()
}

/// An outline as an overlay is told about it: its rectangle in points from the view's top left,
/// cut to the view grown by [`NEAR`] on every side, and its kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listed {
    pub rect: [f32; 4],
    pub kind: u32,
}

/// The outlines an overlay is told about: those within [`NEAR`] points of `view`, topmost first
/// (as `edges` is), at most [`MAX_LISTED`], each cut to `view` grown by [`NEAR`].
/// Save targets come first so ordinary surfaces cannot crowd the reminder out of the shader's list.
pub fn list(edges: &[Edge], view: Rect) -> Vec<Listed> {
    let reach = view.expand(NEAR);
    edges
        .iter()
        .filter(|edge| edge.kind == kinds::SAVE)
        .chain(edges.iter().filter(|edge| edge.kind != kinds::SAVE))
        .filter_map(|edge| {
            let cut = if edge.kind == kinds::SAVE { edge.rect } else { edge.rect.intersect(reach) };
            // An outline must reach the view grown by NEAR; one that merely touches it is too far.
            // In the view's own pixels: the cut moved so the view's corner is the origin.
            let local = cut.translate(-view.min.to_vec2());
            (cut.is_positive() && cut.is_finite()).then(|| Listed {
                rect: [local.min.x, local.min.y, local.width(), local.height()],
                kind: if edge.kind <= kinds::SAVE { edge.kind } else { kinds::GIZMO },
            })
        })
        .take(MAX_LISTED)
        .collect()
}

/// The four strips an overlay may draw in for an outline `rect`, cut to `view`: the [`FRAME`]
/// inside the outline and the [`BAND`] outside it, top, bottom, left, and right, never the
/// inside. They do not overlap. Empty ones are left out.
pub fn strips(rect: Rect, view: Rect) -> Vec<Rect> {
    if !rect.is_positive() || !rect.is_finite() || !view.is_positive() || !view.is_finite() {
        return Vec::new();
    }
    let outer = rect.expand(BAND);
    // Closer than twice the frame, the inside is nothing but frame: its two sides meet in the middle.
    let inner = Rect::from_min_max(
        pos2((rect.min.x + FRAME).min(rect.center().x), (rect.min.y + FRAME).min(rect.center().y)),
        pos2((rect.max.x - FRAME).max(rect.center().x), (rect.max.y - FRAME).max(rect.center().y)),
    );
    [
        Rect::from_min_max(outer.min, pos2(outer.max.x, inner.min.y)),
        Rect::from_min_max(pos2(outer.min.x, inner.max.y), outer.max),
        Rect::from_min_max(pos2(outer.min.x, inner.min.y), pos2(inner.min.x, inner.max.y)),
        Rect::from_min_max(pos2(inner.max.x, inner.min.y), pos2(outer.max.x, inner.max.y)),
    ]
    .into_iter()
    .map(|strip| strip.intersect(view))
    .filter(|strip| strip.is_positive())
    .collect()
}

#[cfg(test)]
#[path = "overlay_edges_tests.rs"]
mod tests;
