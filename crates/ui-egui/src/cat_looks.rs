//! The ribbon's "Cat looks" panel: every look as a picture of the real cat, its size, its mood, and
//! its habits, beside the design. A click changes the cat in the window at once; the choices are
//! the same preferences as on the General page.
use crate::{SolveApp, cat_coat, ui_kit};

const DRAG_KEY: &str = "cat_looks";
/// Preferences' own picture is slot 0 ([`crate::plugin_overlay::cat_still`]).
const FIRST_SLOT: usize = 1;
/// The part of a still picture the cat fills, at any size and in any breed, in the picture's points.
const CAT_IN_PICTURE: [f32; 4] = [62.0, 56.0, 214.0, 154.0];
/// The strip kept free under the panel, in points: the cat walks there, so a new look is seen on it.
const CAT_ROOM: f32 = 120.0;
/// The background choices, as the title bar's cat menu lists them, with their themes.
const BACKGROUNDS: [(&str, &str); 5] =
    [("cream", "solidcat"), ("peach", "solidcat-peach"), ("apricot", "solidcat-apricot"), ("orange", "solidcat-orange"), ("night", "solidcat-dark")];

fn open_id() -> egui::Id {
    egui::Id::unique("cat_looks_open")
}

pub(crate) fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false)
}

/// The ribbon button opens the panel, and closes it again.
pub(crate) fn toggle(ctx: &egui::Context) {
    let open = !is_open(ctx);
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
    ctx.request_repaint();
}

/// Draw the panel when it is open. A tool's own panel uses the same place, so this one waits for it.
pub(crate) fn show(app: &mut SolveApp, ctx: &egui::Context) {
    if !is_open(ctx) || app.home.open || app.dialog.is_some() || app.params.is_some() || app.parts_gallery.open {
        return;
    }
    let viewport = crate::agent_chat::tool_space(app, crate::shell::content_rect(app, app.viewport.rect.unwrap_or_else(|| ctx.content_rect())));
    if !viewport.is_finite() || !viewport.is_positive() {
        return;
    }
    let t = solidcraft_theme::Tokens::get();
    let side = crate::frame::Side::Right;
    let (_, docked) = crate::shell::floating_editor_anchor(app, ctx);
    let moved = crate::frame::dock_offset(ctx, DRAG_KEY);
    let drag_bounds = crate::shell::tool_drag_rect(app, viewport);
    let anchor = crate::frame::offset_anchor(docked, moved, drag_bounds, side);
    // On a short view the choices come first: the panel keeps this much height.
    let mut room = drag_bounds;
    room.max.y = room.bottom().min((viewport.bottom() - CAT_ROOM).max(anchor.y + 320.0));
    let title = tr!(app, "cat.ribbon.looks");
    // Three cards across where the view has the room for them.
    let card = ui_kit::PartCardSize::Medium.width() + ui_kit::PartCardSize::gap();
    let width = (card * 3.0 + t.space_12 * 3.0).min((docked.x - drag_bounds.left()).max(crate::frame::DIALOG_MIN_W));
    let panel =
        ui_kit::Panel::new(title, egui::Id::unique("sc_cat_looks"), anchor, room, side, ui_kit::Panel::feature_frame(ctx, app.ui.layout, side))
            .actions("", tr!(app, "ui.close"))
            .width(width);
    let mut closed = false;
    panel.window(ctx).show(ctx, |ui| {
        let heading = ui_kit::FeatureOptions { icon: "cat_looks", title, drag_key: DRAG_KEY, moved, docked, apply_label: None };
        let (shut, action) = panel.feature(ui, heading, false, true, |ui| {
            contents(app, ui);
            ui_kit::ComputeStatus { text: None, busy: false, applying: false }
        });
        closed = shut || matches!(action, ui_kit::Action::Cancel);
    });
    if closed {
        ctx.data_mut(|d| d.insert_temp(open_id(), false));
    }
}

fn contents(app: &mut SolveApp, ui: &mut egui::Ui) {
    // The first heading sits right under the panel's title: without the space that parts later sections.
    ui_kit::editor_section(ui, "cat_looks_look", tr!(app, "cat.looks.look"), true, |ui| {
        ui.spacing_mut().item_spacing.y = solidcraft_theme::Tokens::get().space_8;
        cards(app, ui);
        cat_coat::chonk_control(app, ui);
        ui.horizontal_wrapped(|ui| {
            let surprise = ui_kit::button(ui, tr!(app, "cat.looks.surprise"), ui_kit::Button::Primary);
            crate::scenario::publish_target("cat_looks:surprise", surprise.rect);
            if surprise.clicked() {
                surprise_me(app, crate::now_ms() as u64);
            }
            let file = ui_kit::button(ui, tr!(app, "cat.coat.file"), ui_kit::Button::Normal);
            crate::scenario::publish_target("cat_looks:file", file.rect);
            if file.clicked() {
                cat_coat::choose_file(app, ui.ctx());
            }
        });
        cat_coat::file_error(app, ui);
        cat_coat::make_link(app, ui);
    });
    ui_kit::settings_section(ui, "cat_looks_mood", tr!(app, "cat.looks.mood"), |ui| {
        crate::prefs::general::cat_energy(app, ui);
        background(app, ui);
        crate::prefs::general::cat_habits(app, ui);
    });
}

/// The looks to show: the built-in ones, then the person's own file once there is one.
fn looks(app: &SolveApp) -> Vec<(&'static str, String)> {
    let mut looks: Vec<(&'static str, String)> = cat_coat::PICKER_COATS.iter().map(|&(id, key)| (id, app.tr(key).to_owned())).collect();
    if !app.preferences.cat_coat_json.is_empty() && cat_coat::Coat::parse(&app.preferences.cat_coat_json).is_ok() {
        looks.push(("file", app.tr("cat.looks.yours").to_owned()));
    }
    looks
}

fn cards(app: &mut SolveApp, ui: &mut egui::Ui) {
    let t = solidcraft_theme::Tokens::get();
    let accent = crate::workspace::tab_accent(&t, "MODEL");
    let gap = ui_kit::PartCardSize::gap();
    let room = ui.available_width();
    let columns = ui_kit::PartCardSize::Medium.columns_in(room).min(3);
    let width = ((room - gap * (columns - 1) as f32) / columns as f32).max(1.0);
    let [w, h] = crate::plugin_overlay::STILL_SIZE.map(|side| side as f32);
    let [left, top, right, bottom] = CAT_IN_PICTURE;
    let shown = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
    let looks = looks(app);
    let mut picked = None;
    for (row, chunk) in looks.chunks(columns).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (column, (id, name)) in chunk.iter().enumerate() {
                let coat = cat_coat::of_look(app, id);
                let picture = crate::plugin_overlay::cat_still(app, ui.ctx(), FIRST_SLOT + row * columns + column, &coat);
                let selected = app.preferences.cat_coat == *id;
                let card = ui_kit::image_card(ui, name, picture, egui::vec2(w, h), shown, width, selected, accent);
                crate::scenario::publish_target(&format!("cat_looks:{id}"), card.rect);
                if card.clicked() {
                    picked = Some(*id);
                }
            }
        });
        ui.add_space(t.space_4);
    }
    if let Some(id) = picked {
        app.preferences.cat_coat = id.into();
        ui.ctx().request_repaint();
    }
}

/// Another look than the one worn now, and a size, both chosen by `seed`.
fn surprise_me(app: &mut SolveApp, seed: u64) {
    // SplitMix64's mixing step: clicks a few milliseconds apart must not give neighboring picks.
    let mut mixed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^= mixed >> 31;
    let looks = looks(app);
    let others: Vec<&'static str> = looks.iter().map(|(id, _)| *id).filter(|id| *id != app.preferences.cat_coat).collect();
    if let Some(id) = others.get((mixed % others.len().max(1) as u64) as usize) {
        app.preferences.cat_coat = (*id).into();
    }
    // The slider's own steps: 0 to 1 by 0.05.
    app.preferences.cat_chonk = ((mixed >> 32) % 21) as f32 * 0.05;
}

fn background(app: &mut SolveApp, ui: &mut egui::Ui) {
    if !crate::edition::SOLIDCAT {
        return;
    }
    let names: Vec<String> = BACKGROUNDS.iter().map(|(slug, _)| app.tr(&format!("cat.menu.{slug}")).to_owned()).collect();
    let theme = crate::prefs::shown_theme(app).to_owned();
    let now = BACKGROUNDS.iter().position(|(_, id)| theme == *id);
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label(app.tr("cat.ribbon.background"));
        let label = now.and_then(|i| names.get(i)).map_or("", String::as_str);
        ui_kit::dropdown_menu(ui, "cat_looks_background", label, |ui| {
            for (i, ((slug, _), name)) in BACKGROUNDS.iter().zip(&names).enumerate() {
                if ui_kit::list_picker(ui, slug, name, now == Some(i)).clicked() {
                    picked = Some(*slug);
                }
            }
        });
    });
    if let Some(slug) = picked {
        crate::toolbar::solidcat_pick(app, &format!("solidcat:background:{slug}"), ui.input(|i| i.time));
    }
}

#[cfg(all(test, feature = "solidcat"))]
mod tests {
    use serde_json::json;

    fn opened() -> crate::scenario::Harness {
        // A test thread registers the built-in cat itself, as SolveApp::new leaves to it.
        crate::cat_overlay::register();
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        h.call("ui.resize", json!({"width":2400,"height":1100}));
        h.frames(3);
        h.step(&json!({"click":{"handle":"ribbon:cat:looks"}})).unwrap();
        h.frames(3);
        h
    }

    #[test]
    fn the_ribbon_opens_the_panel_and_a_click_changes_the_cat_at_once() {
        let mut h = opened();
        for (id, _) in crate::cat_coat::PICKER_COATS.iter().rev() {
            h.step(&json!({"click":{"handle":format!("cat_looks:{id}")}})).unwrap();
            assert_eq!(h.app.preferences.cat_coat, *id);
            assert_eq!(
                crate::cat_coat::themed(&h.app, crate::cat_overlay::ID).palette(),
                crate::cat_coat::of_look(&h.app, id).palette(),
                "the running cat wears {id}"
            );
        }
        // The same button closes it again.
        h.step(&json!({"click":{"handle":"ribbon:cat:looks"}})).unwrap();
        h.frames(2);
        assert!(!h.app.home.open);
    }

    /// The panel shows at once with its cards, and their pictures come one a frame.
    #[test]
    fn the_panel_opens_at_once_and_its_six_pictures_come_one_a_frame() {
        crate::cat_overlay::register();
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        h.app.plugin_shaders.overlay.pretend_stills();
        h.call("ui.resize", json!({"width":2400,"height":1100}));
        h.frames(3);
        super::toggle(&h.ctx);
        let looks = crate::cat_coat::PICKER_COATS.len();
        assert_eq!(looks, 6);
        let mut drawn = 0;
        // Two frames to spare for the window's own layout.
        for frame in 0..looks + 2 {
            h.frame();
            let now = h.app.plugin_shaders.overlay.stills_drawn();
            assert!(now <= drawn + 1, "frame {frame} drew {} pictures", now - drawn);
            drawn = now;
            if frame == 1 {
                assert!(drawn < looks);
                for (id, _) in crate::cat_coat::PICKER_COATS {
                    assert!(crate::scenario::rect_of(&format!("cat_looks:{id}")).is_some(), "{id} has its card before its picture");
                }
            }
        }
        assert_eq!(drawn, looks);
    }

    #[test]
    fn the_first_heading_sits_right_under_the_title() {
        let _h = opened();
        let body = crate::scenario::rect_of("dialog:body:viewport").unwrap();
        let card = crate::scenario::rect_of("cat_looks:default").unwrap();
        assert!(card.top() - body.top() <= 52.0, "{} pt above the first picture", card.top() - body.top());
    }

    #[test]
    fn a_new_profile_shows_which_background_it_has() {
        let h = crate::scenario::Harness::new();
        let theme = crate::prefs::shown_theme(&h.app);
        assert!(super::BACKGROUNDS.iter().any(|(_, id)| theme == *id), "{theme} is none of the backgrounds");
    }

    #[test]
    fn the_built_in_cat_sees_the_model_without_the_plugin_switch() {
        crate::cat_overlay::register();
        let h = crate::scenario::Harness::new();
        assert!(!h.app.preferences.overlay_depth, "the switch for other plugins stays off");
        assert!(crate::plugin_overlay::own_cat(crate::cat_overlay::ID));
        assert!(!crate::plugin_overlay::own_cat("someone-elses-cat"));
    }

    #[test]
    fn a_look_and_a_size_survive_a_restart() {
        let mut h = opened();
        h.step(&json!({"click":{"handle":"cat_looks:persian"}})).unwrap();
        h.app.preferences.cat_chonk = 0.8;
        let mut again = crate::SolveApp::new(solidcraft_engine::Session::default(), Default::default());
        again.load_prefs(&h.app.prefs());
        assert_eq!(again.preferences.cat_coat, "persian");
        assert_eq!(again.preferences.cat_chonk, 0.8);
    }

    #[test]
    fn surprise_me_always_changes_the_look_and_reaches_every_one() {
        let mut h = crate::scenario::Harness::new();
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..400 {
            let before = h.app.preferences.cat_coat.clone();
            super::surprise_me(&mut h.app, seed);
            assert_ne!(h.app.preferences.cat_coat, before);
            assert!((0.0..=1.0).contains(&h.app.preferences.cat_chonk));
            seen.insert(h.app.preferences.cat_coat.clone());
        }
        assert_eq!(seen.len(), crate::cat_coat::PICKER_COATS.len());
    }
}
