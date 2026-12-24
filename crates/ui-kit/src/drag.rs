//! Reordering chrome shared by the ribbon and editable navigation bar.
use solidcraft_theme::Tokens;

#[derive(Clone, Copy, Debug)]
pub struct ReorderPayload<T> {
    pub id: T,
    pub from_menu: bool,
}

pub fn insertion_marker(painter: &egui::Painter, x: f32, top: f32, bottom: f32) -> egui::Rect {
    insertion_marker_with_ink(painter, x, top, bottom, Tokens::get().accent)
}

pub fn insertion_marker_with_ink(painter: &egui::Painter, x: f32, top: f32, bottom: f32, ink: egui::Color32) -> egui::Rect {
    let rect = egui::Rect::from_min_max(egui::pos2(x - 1.0, top), egui::pos2(x + 1.0, bottom));
    painter.rect_filled(rect, 1, ink);
    rect
}

/// Points a second a list scrolls under a drag held at its very edge.
const HELD_DRAG_SCROLL_SPEED: f32 = 600.0;

/// A drag held near an end of the scroll area `ui` draws in scrolls it that way, faster the nearer
/// the end and at full speed past it: sideways along a strip (`vertical` false, the History bar,
/// #28536) or up and down a list (the Browser's rows and the side History, #30727), so a row can be
/// dropped where it was out of view. Only once egui has decided the press is a drag (it moved
/// farther than a click may, at any time since the press, or was held longer than a click lasts):
/// a click on something that drags at once (the History marker) by the edge scrolls nothing, and
/// neither does the frame the button is released on, where the drop lands. Where the pointer is
/// across that direction is the caller's to check. Returns whether it asked the list to scroll.
pub fn held_drag_scroll(ui: &egui::Ui, pointer: egui::Pos2, vertical: bool) -> bool {
    if !ui.input(|i| i.pointer.is_decidedly_dragging() && !i.pointer.any_released()) {
        return false;
    }
    let band = Tokens::get().space_24;
    let view = ui.clip_rect();
    let (at, start, end) = if vertical { (pointer.y, view.top(), view.bottom()) } else { (pointer.x, view.left(), view.right()) };
    let near = |depth: f32| (depth / band).clamp(0.0, 1.0);
    let pull = near(start + band - at) - near(at - (end - band));
    if pull == 0.0 || !pull.is_finite() {
        return false;
    }
    let step = pull * HELD_DRAG_SCROLL_SPEED * ui.input(|i| i.stable_dt).min(0.1);
    let delta = if vertical { egui::vec2(0.0, step) } else { egui::vec2(step, 0.0) };
    ui.scroll_with_delta_animation(delta, egui::style::ScrollAnimation::none());
    ui.ctx().request_repaint();
    true
}

/// Whether `pointer` is where a drag scrolls the list `ui` draws up and down
/// ([`held_drag_scroll`]): over the list's width, and from one edge band above its top to one below
/// its bottom (a drag that overshoots the edge a little still scrolls), so a drag carried on farther,
/// to another panel, leaves the list where it is.
pub fn in_held_drag_reach(ui: &egui::Ui, pointer: egui::Pos2) -> bool {
    ui.clip_rect().expand2(egui::vec2(0.0, Tokens::get().space_24)).contains(pointer)
}

/// What a list's row that can be dragged to another place senses. A finger has no wheel and hardly
/// hits a scroll bar, so its drag over the rows scrolls the list ([`list_scroll_source`]) and the
/// rows only take taps; after a mouse, a drag moves the row.
pub fn row_sense() -> egui::Sense {
    if solidcraft_theme::touch() { egui::Sense::click() } else { egui::Sense::click_and_drag() }
}

/// What scrolls a list whose rows sense [`row_sense`]: its bar and the wheel, and a finger's drag.
pub fn list_scroll_source() -> egui::scroll_area::ScrollSource {
    use egui::scroll_area::{DragScroll, ScrollSource};
    let drag = if solidcraft_theme::touch() { DragScroll::Always } else { DragScroll::Never };
    ScrollSource { scroll_bar: true, mouse_wheel: true, drag }
}

/// Where a finger taps something `rect` tall whose looks keep their size: as tall as
/// [`solidcraft_theme::TOUCH_TARGET`], about its middle. After a mouse, `rect` itself.
pub fn touch_reach(rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), solidcraft_theme::target(rect.height())))
}

/// A gap before the first centre to the right of the pointer; hostile coordinates append.
pub fn drop_index(x: f32, centres: impl IntoIterator<Item = f32>) -> usize {
    let mut count = 0;
    for centre in centres {
        if x.is_finite() && centre.is_finite() && x < centre {
            return count;
        }
        count += 1;
    }
    count
}

#[cfg(test)]
mod touch_tests {
    use super::*;
    use egui::scroll_area::DragScroll;

    /// After a mouse a drag moves the row and never the list; after a finger it's the other way
    /// around, and a small chip is tapped over a finger's height. Rows grow with it.
    #[test]
    fn a_finger_scrolls_a_list_by_its_rows() {
        let chip = egui::Rect::from_min_size(egui::pos2(10.0, 6.0), egui::vec2(28.0, 28.0));
        assert!(row_sense().senses_drag() && list_scroll_source().drag == DragScroll::Never);
        assert_eq!((touch_reach(chip), crate::tree_row_height()), (chip, crate::TREE_ROW_HEIGHT));
        let docked = crate::history_width(false);
        solidcraft_theme::set_touch(true);
        let (sense, source, reach, row) = (row_sense(), list_scroll_source(), touch_reach(chip), crate::tree_row_height());
        let docked_after = crate::history_width(false);
        solidcraft_theme::set_touch(false);
        assert_eq!(docked_after, docked, "the panel layout keeps this width");
        assert!(sense.senses_click() && !sense.senses_drag());
        assert!(source.drag == DragScroll::Always && source.scroll_bar && source.mouse_wheel);
        assert_eq!((reach.center(), reach.size()), (chip.center(), egui::vec2(28.0, 40.0)));
        assert_eq!(row, solidcraft_theme::TOUCH_TARGET);
    }
}
