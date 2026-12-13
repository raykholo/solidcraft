use super::*;
use egui::{LayerId, Order, RawInput, vec2};

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

fn edge(r: Rect, kind: u32) -> Edge {
    Edge { rect: r, kind, layer: LayerId::new(Order::Middle, Id::unique(("edge", kind))) }
}

/// Whether `p` is more than `FRAME` points inside `outline`.
fn deep_inside(outline: Rect, p: egui::Pos2) -> bool {
    outline.shrink(FRAME).contains(p)
}

#[test]
fn the_inside_is_never_touched() {
    let view = rect(0.0, 0.0, 400.0, 300.0);
    for outline in [rect(100.0, 80.0, 120.0, 90.0), rect(100.0, 80.0, 3.0, 90.0), rect(100.0, 80.0, 4.0, 4.0), rect(-30.0, -20.0, 80.0, 60.0)] {
        let strips = strips(outline, view);
        for x in -40..440 {
            for y in -40..340 {
                // Sample the centre of each half-point cell.
                let p = pos2(x as f32 * 0.5 + 0.25, y as f32 * 0.5 + 0.25);
                let hit = strips.iter().filter(|s| s.contains(p)).count();
                assert!(hit <= 1, "strips overlap at {p:?} for {outline:?}");
                if deep_inside(outline, p) {
                    assert_eq!(hit, 0, "{p:?} is more than {FRAME} points inside {outline:?}");
                }
            }
        }
    }
}

#[test]
fn the_strips_are_the_frame_and_the_band_and_nothing_else() {
    let view = rect(0.0, 0.0, 1000.0, 1000.0);
    let outline = rect(300.0, 300.0, 100.0, 100.0);
    let strips = strips(outline, view);
    assert_eq!(strips.len(), 4);
    let covered = |p: egui::Pos2| strips.iter().any(|s| s.contains(p));
    // Just inside the frame, on the frame, and at the edge of the band: covered.
    assert!(covered(pos2(301.0, 350.0)), "the frame");
    assert!(covered(pos2(350.0, 301.9)), "the frame, top");
    assert!(covered(pos2(299.0, 350.0)), "just outside");
    assert!(covered(pos2(276.5, 350.0)), "the far side of the band");
    assert!(covered(pos2(276.5, 276.5)), "the corner of the band");
    assert!(covered(pos2(423.5, 423.5)), "the opposite corner");
    // More than 24 points out, and the inside: not covered.
    assert!(!covered(pos2(275.0, 350.0)));
    assert!(!covered(pos2(425.0, 350.0)));
    assert!(!covered(pos2(350.0, 350.0)));
    assert!(!covered(pos2(303.0, 350.0)), "more than 2 points inside");
    assert!(!covered(pos2(350.0, 397.5)), "more than 2 points inside, bottom");
}

#[test]
fn the_strips_stay_in_the_view_and_a_bad_outline_has_none() {
    let view = rect(0.0, 0.0, 100.0, 100.0);
    for strip in strips(rect(60.0, 60.0, 200.0, 200.0), view) {
        assert!(view.contains_rect(strip), "{strip:?}");
    }
    assert!(strips(rect(500.0, 500.0, 10.0, 10.0), view).is_empty(), "far outside the view");
    assert!(strips(Rect::NOTHING, view).is_empty());
    assert!(strips(rect(0.0, 0.0, f32::NAN, 5.0), view).is_empty());
    assert!(strips(rect(0.0, 0.0, 5.0, 5.0), Rect::NOTHING).is_empty());
}

#[test]
fn an_overlay_is_told_of_sixteen_edges_cut_to_the_view() {
    let view = rect(100.0, 50.0, 400.0, 300.0);
    // Twenty panels over the view: only sixteen, the first sixteen.
    let many: Vec<Edge> = (0..20).map(|i| edge(rect(110.0 + i as f32, 60.0, 50.0, 50.0), (i % 4) as u32)).collect();
    let listed = list(&many, view);
    assert_eq!(listed.len(), MAX_LISTED);
    assert_eq!(listed[0].rect, [10.0, 10.0, 50.0, 50.0]);
    assert_eq!(listed[0].kind, 0);
    assert_eq!(listed[3].kind, 3);
    assert_eq!(listed[15].rect[0], 25.0);
    // Cut to the view grown by 24 points, so a big panel's size beyond it is not given away.
    let big = edge(rect(-1000.0, -1000.0, 5000.0, 5000.0), 0);
    assert_eq!(list(&[big], view)[0].rect, [-24.0, -24.0, 448.0, 348.0]);
    // A panel 10 points off the view is listed, one 30 points off is not, and nothing is listed
    // for an outline of no size.
    assert_eq!(list(&[edge(rect(510.0, 100.0, 80.0, 80.0), 1)], view).len(), 1);
    assert!(list(&[edge(rect(530.0, 100.0, 80.0, 80.0), 1)], view).is_empty());
    assert!(list(&[edge(rect(150.0, 100.0, 0.0, 80.0), 1)], view).is_empty());
    // A kind outside the four is not passed on.
    assert_eq!(list(&[edge(rect(150.0, 100.0, 80.0, 80.0), 77)], view)[0].kind, kinds::GIZMO);
}

#[test]
fn save_target_survives_a_full_shader_edge_list() {
    let view = rect(100.0, 200.0, 800.0, 600.0);
    // Edges arrive topmost first; the application bar's Save can follow all the panels.
    let mut edges: Vec<_> = (0..MAX_LISTED)
        .map(|i| edge(rect(110.0 + i as f32, 210.0, 50.0, 50.0), kinds::PANEL))
        .collect();
    let ordinary = list(&edges, view);
    edges.push(edge(rect(140.0, 10.0, 28.0, 28.0), kinds::SAVE));
    let listed = list(&edges, view);
    assert_eq!(listed.len(), MAX_LISTED);
    assert_eq!(listed[0].kind, kinds::SAVE);
    assert_eq!(listed[0].rect, [40.0, -190.0, 28.0, 28.0]);
    assert_eq!(&listed[1..], &ordinary[..MAX_LISTED - 1]);
}

/// One frame of a context: `body` runs with the context and the root layer, once.
fn frame(ctx: &Context, body: impl FnMut(&Context)) -> egui::FullOutput {
    let mut body = body;
    let mut out = ctx.run_ui(RawInput::default(), |ui| body(ui.ctx()));
    out.textures_delta.clear();
    out
}

#[test]
fn nothing_is_kept_or_drawn_without_an_overlay() {
    let ctx = crate::test_support::context();
    let layer = LayerId::new(Order::Middle, Id::unique("panel"));
    let out = frame(&ctx, |ctx| record(ctx, layer, rect(10.0, 10.0, 100.0, 100.0), kinds::PANEL));
    assert!(out.shapes.is_empty(), "no band is drawn");
    frame(&ctx, |ctx| assert!(edges(ctx).is_empty()));
}

#[test]
fn edges_are_the_previous_frames_topmost_first_and_lapse() {
    let ctx = crate::test_support::context();
    let low = LayerId::new(Order::Middle, Id::unique("low"));
    let high = LayerId::new(Order::Foreground, Id::unique("high"));
    let paint = |ctx: &Context| {
        enable(ctx, None);
        record(ctx, low, rect(10.0, 10.0, 100.0, 100.0), kinds::PANEL);
        record(ctx, low, rect(10.0, 10.0, 100.0, 100.0), kinds::PANEL);
        record(ctx, high, rect(50.0, 50.0, 80.0, 80.0), kinds::MENU);
        record(ctx, low, rect(f32::NAN, 0.0, 5.0, 5.0), kinds::BAR);
    };
    frame(&ctx, paint);
    frame(&ctx, |ctx| {
        // Read during the next frame, before it records anything: the frame before.
        let seen = edges(ctx);
        assert_eq!(seen.len(), 2, "a repeat and a bad rectangle are not kept: {seen:?}");
        assert_eq!(seen[0].kind, kinds::MENU, "topmost first: the one painted last");
        assert_eq!(seen[1].kind, kinds::PANEL);
        enable(ctx, None);
    });
    // A frame that paints none leaves nothing for the next one, and an overlay turned off lapses.
    frame(&ctx, |ctx| enable(ctx, None));
    frame(&ctx, |ctx| assert!(edges(ctx).is_empty()));
    frame(&ctx, |_| {});
    frame(&ctx, |ctx| assert!(edges(ctx).is_empty()));
}

#[test]
fn a_band_is_drawn_after_each_surface_only_once_the_overlay_has_a_picture() {
    let ctx = crate::test_support::context();
    let layer = LayerId::new(Order::Middle, Id::unique("bar"));
    let view = rect(0.0, 0.0, 500.0, 400.0);
    let texture = TextureId::Managed(7);
    let without = frame(&ctx, |ctx| {
        enable(ctx, None);
        record(ctx, layer, rect(100.0, 100.0, 200.0, 50.0), kinds::BAR);
    });
    let with = frame(&ctx, |ctx| {
        enable(ctx, Some(Band { texture, view }));
        record(ctx, layer, rect(100.0, 100.0, 200.0, 50.0), kinds::BAR);
    });
    assert_eq!(with.shapes.len(), without.shapes.len() + 4, "four strips");
    // The strips are what was clipped to.
    let wanted = strips(rect(100.0, 100.0, 200.0, 50.0), view);
    for strip in wanted {
        assert!(with.shapes.iter().any(|s| s.clip_rect == strip), "{strip:?}");
    }
}
