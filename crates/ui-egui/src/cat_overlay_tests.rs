use super::*;
use crate::scenario::Harness;

fn harness() -> Harness {
    crate::i18n::install();
    // Unit tests opt into the cat package on their own thread.
    register();
    Harness::new()
}

#[test]
fn the_package_parses_like_an_installed_one() {
    register();
    let manifest = crate::builtin_plugins::manifest(ID).unwrap();
    assert_eq!(manifest.id, ID);
    assert!(manifest.runtime.is_none(), "shaders and themes only: no component");
    let shaders: Vec<_> = manifest.shaders.iter().map(|s| (s.id.as_str(), s.animated)).collect();
    assert_eq!(shaders, [("pointer-cat", true), ("cat-still", false)]);
    assert!(manifest.shaders.iter().all(|s| s.kind == solidcraft_engine::plugin::shader::ShaderKind::Overlay && s.atlas.is_some()));
    assert_eq!(manifest.themes.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["day", "night"]);
}

#[test]
fn the_cat_is_listed_with_its_overlays_and_themes() {
    register();
    let (plugins, skipped) = crate::plugins::inventory(None, std::iter::empty());
    assert!(skipped.is_empty());
    let cat = plugins.iter().find(|p| p.id == ID).expect("the cat is always installed");
    assert_eq!(cat.overlays.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), [ANIMATED, STILL]);
    assert_eq!(
        cat.themes.iter().map(|(key, _, _)| key.as_str()).collect::<Vec<_>>(),
        ["plugin:cat-chases-mouse/day", "plugin:cat-chases-mouse/night"]
    );
    assert!(cat.themes.iter().all(|(_, name, _)| !name.is_empty()));
    assert!(cat.shader_settings.contains_key(ANIMATED) && cat.shader_settings.contains_key(STILL));
}

#[test]
fn both_shaders_pass_the_checks_an_installed_overlay_passes() {
    let h = harness();
    for key in [ANIMATED, STILL] {
        let folder = crate::plugin_shaders::folder_of(&h.app, key).expect("the built-in package offers it");
        let loaded = crate::plugin_shaders::load(folder, key.to_owned(), Default::default(), 8192).unwrap_or_else(|e| panic!("{key}: {e}"));
        assert_eq!(loaded.kind, solidcraft_engine::plugin::shader::ShaderKind::Overlay);
        // The overlay binds its atlas and palette mask; the theme cursor is separate.
        assert!(loaded.shader.textures.is_empty(), "no theme picture is an overlay texture");
        assert_eq!(loaded.textures.len(), 2, "atlas and palette mask");
        assert_eq!(loaded.textures[0][0].0, loaded.textures[1][0].0);
        assert_eq!(loaded.animated, key == ANIMATED);
        assert_eq!(loaded.state.is_some(), key == ANIMATED);
        let [width, height] = loaded.textures[0][0].0;
        assert!(width > 0 && height > 0);
    }
}

/// Both overlays load from what is here now, as `plugin_overlay` loads them.
fn loads() -> bool {
    let load = |key: &str| crate::plugin_shaders::load(crate::builtin_plugins::folder(ID), key.to_owned(), Default::default(), 8192);
    [ANIMATED, STILL].into_iter().all(|key| load(key).is_ok())
}

#[test]
fn the_cat_waits_for_pictures_that_arrive_late() {
    let mut h = harness();
    // After the harness, whose own frames ask for other pictures.
    crate::cat_pictures::beside_the_page();
    want_pictures(&h.app, Some(true));
    assert!(crate::cat_pictures::take_wanted().is_empty(), "no cat is on yet");
    apply(&mut h.app, false, Some(true));
    assert!(is_on(&h.app), "the cat is on before its pictures");
    want_pictures(&h.app, Some(true));
    assert!(!pictures_here() && !loads());
    assert!(state(&h.app, Some(true)).ends_with("waiting for its pictures"));
    assert!(crate::builtin_plugins::manifest(ID).is_ok(), "the package itself is there");
    assert_eq!(crate::cat_pictures::fetch_for_test(), 2);
    assert!(pictures_here() && loads());
    assert!(state(&h.app, Some(true)).starts_with("running"));
}

#[test]
fn pictures_that_never_arrive_leave_no_cat_and_no_message() {
    let mut h = harness();
    // After the harness, whose own frames ask for other pictures.
    crate::cat_pictures::beside_the_page();
    apply(&mut h.app, false, Some(true));
    want_pictures(&h.app, Some(true));
    for file in crate::cat_pictures::take_wanted() {
        crate::cat_pictures::arrived(file, Err("HTTP 404".into()));
    }
    for _ in 0..3 {
        apply(&mut h.app, false, Some(true));
        want_pictures(&h.app, Some(true));
        log_state(&mut h.app, Some(true));
    }
    assert!(!pictures_here() && h.app.status.is_none(), "the log alone says so");
    assert!(is_on(&h.app) && !chosen(&h.app), "nobody switched the cat off");
    assert!(crate::cat_pictures::take_wanted().is_empty(), "no try in every frame");
    assert!(crate::cat_pictures::came_back());
    assert_eq!(crate::cat_pictures::fetch_for_test(), 2);
    assert!(pictures_here() && loads());
}

#[test]
fn pictures_that_arrive_after_the_cat_was_switched_off_do_not_bring_it_back() {
    let mut h = harness();
    // After the harness, whose own frames ask for other pictures.
    crate::cat_pictures::beside_the_page();
    apply(&mut h.app, false, Some(true));
    want_pictures(&h.app, Some(true));
    set_on(&mut h.app, false, false);
    assert_eq!(crate::cat_pictures::fetch_for_test(), 2);
    apply(&mut h.app, false, Some(true));
    assert!(!is_on(&h.app) && h.app.preferences.overlay_shader.is_empty());
    set_on(&mut h.app, true, false);
    assert!(is_on(&h.app) && pictures_here(), "switched on again, it has them at once");
}

#[test]
fn the_start_page_does_not_ask_for_the_cat_and_the_first_design_does() {
    let mut h = harness();
    // After the harness, whose own frames ask for other pictures.
    crate::cat_pictures::beside_the_page();
    apply(&mut h.app, false, Some(true));
    h.app.home.open = true;
    want_pictures(&h.app, Some(true));
    assert!(is_on(&h.app) && crate::cat_pictures::take_wanted().is_empty());
    h.app.home.open = false;
    want_pictures(&h.app, Some(true));
    assert_eq!(crate::cat_pictures::fetch_for_test(), 2);
}

#[test]
fn a_cat_that_is_off_or_cannot_run_is_not_downloaded() {
    let mut h = harness();
    // After the harness, whose own frames ask for other pictures.
    crate::cat_pictures::beside_the_page();
    apply(&mut h.app, false, Some(true));
    for compute in [None, Some(false)] {
        want_pictures(&h.app, compute);
    }
    set_on(&mut h.app, false, false);
    want_pictures(&h.app, Some(true));
    assert!(crate::cat_pictures::take_wanted().is_empty());
}

#[test]
fn a_device_too_small_for_the_atlas_refuses_it_by_name() {
    let h = harness();
    let folder = crate::plugin_shaders::folder_of(&h.app, STILL).unwrap();
    let error = crate::plugin_shaders::load(folder, STILL.to_owned(), Default::default(), 1024).err().unwrap();
    assert!(error.starts_with("cat-atlas.png: ") && error.contains("1024") && error.contains("graphics card"), "{error}");
}

#[test]
fn a_turned_off_cat_offers_no_folder() {
    let mut h = harness();
    h.app.preferences.disabled_plugins.insert(ID.to_owned());
    assert!(crate::plugin_shaders::folder_of(&h.app, ANIMATED).is_none());
}

#[test]
fn a_new_profile_has_the_animated_cat_on() {
    let mut h = harness();
    assert!(h.app.preferences.overlay_shader.is_empty() && !is_on(&h.app));
    apply(&mut h.app, false, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, ANIMATED);
    assert!(is_on(&h.app));
    assert!(!chosen(&h.app), "the default is not a choice");
    apply(&mut h.app, false, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, ANIMATED, "and it stays");
}

#[test]
fn nothing_is_turned_on_before_the_device_is_known_or_where_it_cannot_run() {
    let mut h = harness();
    apply(&mut h.app, false, None);
    assert!(h.app.preferences.overlay_shader.is_empty());
    apply(&mut h.app, false, Some(false));
    assert!(h.app.preferences.overlay_shader.is_empty(), "no compute shaders, as on WebGL2");
    apply(&mut h.app, false, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, ANIMATED, "a device that can run it gets it");
}

/// Nothing is said about a missing cat before the device is known, nor where the app draws the cat itself.
#[test]
fn where_a_cat_can_be_drawn_its_settings_name_nothing_missing() {
    let mut h = harness();
    assert_eq!(cannot_run(&h.app), None);
    h.app.cat_overlay.pretend_simple = true;
    assert_eq!(cannot_run(&h.app), None);
    assert_eq!(why_not(&h.app, Some(true)), None);
    let why = why_not(&h.app, Some(false)).expect("a device that can't run the cat says so");
    assert!(!why.is_empty() && why != "cat.overlay.no_compute", "{why}");
}

/// Without compute shaders SolidCat draws the cat itself: a new profile has it, and downloads the
/// drawing alone, since the cat as it was drawn needs no mask.
#[test]
fn a_window_without_compute_shaders_gets_the_simple_cat() {
    let mut h = harness();
    assert_eq!(runs(&h.app), None, "no graphics device yet");
    h.app.cat_overlay.pretend_simple = true;
    h.app.home.open = false;
    crate::cat_pictures::beside_the_page();
    sync(&mut h.app, &h.ctx);
    assert!(is_on(&h.app) && !chosen(&h.app));
    assert!(state(&h.app, Some(true)).ends_with("waiting for its pictures"));
    assert_eq!(crate::cat_pictures::fetch_for_test(), 1);
    assert!(state(&h.app, Some(true)).starts_with("running without compute shaders"));
    set_on(&mut h.app, false, false);
    sync(&mut h.app, &h.ctx);
    assert!(!is_on(&h.app), "switched off, it stays off");
}

#[test]
fn turning_it_off_is_kept() {
    let mut h = harness();
    apply(&mut h.app, false, Some(true));
    set_on(&mut h.app, false, false);
    assert!(h.app.preferences.overlay_shader.is_empty() && !is_on(&h.app));
    for _ in 0..3 {
        apply(&mut h.app, false, Some(true));
    }
    assert!(h.app.preferences.overlay_shader.is_empty(), "the default does not turn it back on");
    // The preferences are what is stored: a new run from them keeps it off.
    let stored = h.app.preferences.clone();
    let mut later = harness();
    later.app.preferences = stored;
    apply(&mut later.app, false, Some(true));
    assert!(later.app.preferences.overlay_shader.is_empty() && !is_on(&later.app));
    set_on(&mut later.app, true, false);
    assert_eq!(later.app.preferences.overlay_shader, ANIMATED);
}

#[test]
fn switching_the_overlay_off_in_the_plugins_page_is_a_choice_too() {
    let mut h = harness();
    apply(&mut h.app, false, Some(true));
    h.app.preferences.overlay_shader.clear();
    apply(&mut h.app, false, Some(true));
    assert!(h.app.preferences.overlay_shader.is_empty());
    assert!(chosen(&h.app));
    apply(&mut h.app, false, Some(true));
    assert!(h.app.preferences.overlay_shader.is_empty(), "it stays off");
}

#[test]
fn another_plugins_overlay_is_left_alone() {
    let mut h = harness();
    h.app.preferences.overlay_shader = "other/overlay".into();
    for _ in 0..3 {
        apply(&mut h.app, false, Some(true));
    }
    assert_eq!(h.app.preferences.overlay_shader, "other/overlay");
}

#[test]
fn reduced_motion_shows_the_still_cat_and_ends_with_the_animated_one() {
    let mut h = harness();
    apply(&mut h.app, true, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, STILL, "a new profile asking for reduced motion starts still");
    apply(&mut h.app, true, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, STILL);
    apply(&mut h.app, false, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, ANIMATED);
    apply(&mut h.app, true, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, STILL, "the animated cat gives way");
    assert!(!chosen(&h.app), "following the system is not a choice");
}

#[test]
fn a_stored_still_choice_is_not_undone_by_a_normal_start() {
    let mut h = harness();
    h.app.preferences.overlay_shader = STILL.into();
    apply(&mut h.app, false, Some(true));
    assert_eq!(h.app.preferences.overlay_shader, STILL);
}

#[test]
fn the_switch_is_on_the_page_and_turns_the_cat_on_and_off() {
    let mut h = harness();
    apply(&mut h.app, false, Some(true));
    let ctx = crate::fonts::test_context();
    for _ in 0..3 {
        let mut output = crate::test_support::frame(
            &ctx,
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() },
            |ui| crate::ui_kit::scope(ui, |ui| settings(&mut h.app, ui)),
        );
        output.textures_delta.clear();
    }
    assert!(crate::scenario::rect_of("cat_overlay:switch").is_some());
    assert!(crate::scenario::rect_of("cat_overlay:size").is_some(), "the size slider shows while the cat is on");
    set_on(&mut h.app, false, false);
    assert!(!is_on(&h.app));
    crate::scenario::clear_handles();
    let mut output = crate::test_support::frame(
        &ctx,
        egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() },
        |ui| crate::ui_kit::scope(ui, |ui| settings(&mut h.app, ui)),
    );
    output.textures_delta.clear();
    assert!(crate::scenario::rect_of("cat_overlay:size").is_none());
}

#[test]
fn the_cat_reads_the_tree_and_the_signals_in_its_sixteen_values() {
    let mut h = harness();
    let manifest = crate::builtin_plugins::manifest(ID).unwrap();
    let declared: Vec<_> = manifest.values.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(declared.len(), crate::cat_signals::SLOTS, "one declared value per slot");
    assert_eq!(&declared[..2], ["perch-x", "perch-y"]);
    h.app.cat_tree.anchors = [10.0, 20.0, 30.0, 40.0, 1.0, 50.0, 60.0, 0.5];
    h.app.preferences.cat_night_naps = true;
    sync(&mut h.app, &h.ctx);
    let values = h.app.session.plugin_state.shader_values.get(ID);
    assert_eq!(values[..8], h.app.cat_tree.anchors);
    assert_eq!(values[14], crate::cat_signals::mask_of(&h.app) as f32);
    assert!((0.0..24.0).contains(&values[13]), "the local hour: {}", values[13]);
}

#[test]
#[cfg(feature = "solidcat")]
fn solidcat_defaults_to_the_builtin_cat() {
    let mut h = harness();
    apply(&mut h.app, false, Some(true));
    assert!(is_on(&h.app));
    crate::cat_helper::on_pet(&mut h.app);
    assert_eq!(h.app.session.plugin_state.shader_values.get(ID)[15], 1.0);
    crate::cat_helper::on_feed(&mut h.app);
    assert_eq!(h.app.session.plugin_state.shader_values.get(ID)[15], -2.0);
    h.app.help.cat_helper.answer(crate::cat_helper::Answer::NotNow, 1.0);
    assert!(is_on(&h.app));
}

#[test]
fn energy_controls_the_packaged_visit_machine() {
    // Read the authored visit machine: bundled WGSL is renamed by the minifier, and the source
    // writes its floats short (`0.` for `0.0`) to stay under the size limit.
    let source = include_str!("../../../vendor/solidcat/src/pointer-cat.wgsl").replace(".0", ".");
    assert!(source.contains("let energy = clamp(sc.settings.y,0.,3.);"), "energy is settings.y, 0 to 3");
    assert!(source.contains("(energy == 0. || quiet >= 4.)"), "a calm cat settles down after a visit");
    assert!(source.contains("else if (energy > 0. && inside && !(trots() && idle_s > 18./energy)) {"), "only an energetic cat follows the pointer");
    for (setting, expected) in [("calm", 0.0), ("playful", 1.0), ("zoomies", 2.0), ("chaos", 3.0)] {
        assert_eq!(crate::cat_signals::energy(setting, "", false), expected);
    }
}

#[test]
#[cfg(feature = "solidcat")]
fn pet_and_feed_say_so_when_no_cat_is_running() {
    let mut h = harness();
    apply(&mut h.app, false, Some(true));
    set_on(&mut h.app, false, false);
    assert!(!crate::cat_overlay::action(&mut h.app, true), "no overlay draws in a test, so no cat runs");
    let asleep = h.app.tr_by_id("cat.overlay.asleep");
    assert!(h.app.messages.iter().any(|m| m.text == asleep), "the off cat says it is asleep");
    set_on(&mut h.app, true, false);
    assert!(!crate::cat_overlay::action(&mut h.app, false));
    let waiting = h.app.tr_by_id("cat.overlay.not_running");
    assert!(h.app.messages.iter().any(|m| m.text == waiting), "an on cat that is not drawing says so");
    assert!(h.app.cat_overlay.action < 0, "the treat is still queued for when it starts");
}

#[test]
fn the_built_in_cat_package_passes_the_plugin_checks() {
    let _h = harness();
    let manifest = crate::builtin_plugins::manifest(ID);
    assert!(manifest.is_ok(), "the built-in cat's manifest: {:?}", manifest.err());
}

/// The packaged shaders compile against this host's overlay inputs, both ways an overlay is placed:
/// a field the host does not give (an older draft's `occupied`) fails here, not on a person's screen.
#[test]
fn the_built_in_cat_shaders_compile_against_this_host() {
    let _h = harness();
    for shader in [ANIMATED, STILL] {
        for path in [solidcraft_engine::plugin::shader::PlacePath::Compute, solidcraft_engine::plugin::shader::PlacePath::Render] {
            let loaded = crate::plugin_shaders::load_placed(crate::builtin_plugins::folder(ID), shader.to_owned(), Default::default(), 8192, path);
            assert!(loaded.is_ok(), "{shader} ({path:?}): {:?}", loaded.err());
        }
    }
}

#[test]
fn save_target_keeps_its_kind_and_position_outside_the_view() {
    use solidcraft_ui_kit::overlay_edges::{Edge, kinds, list};
    let rect = egui::Rect::from_min_size(egui::pos2(100.0, 10.0), egui::vec2(28.0, 28.0));
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 200.0), egui::vec2(1000.0, 600.0));
    let edges = list(&[Edge { rect, kind: kinds::SAVE, layer: egui::LayerId::background() }], view);
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].kind, 4);
    assert_eq!(edges[0].rect, [100.0, -190.0, 28.0, 28.0]);
}

/// A design with changes that are 20 minutes old asks to be saved in SolidCat, and stops when the
/// preference is off or the design is saved.
#[test]
fn saved_design_and_disabled_preference_do_not_signal_a_save_nudge() {
    let mut h = harness();
    h.app.run("solid.box", serde_json::json!({"length":2,"width":3,"height":4})).unwrap();
    let Some(before) = web_time::Instant::now().checked_sub(std::time::Duration::from_secs(20 * 60)) else { return };
    // The command above started the clock; start it again, 20 minutes ago.
    *h.app.unsaved_clock.borrow_mut() = Default::default();
    h.app.unsaved_clock.borrow_mut().update(&h.app.session.document_id, true, before);
    h.app.preferences.cat_save_nudge = true;
    h.app.preferences.cat_save_nudge_minutes = 10;
    assert_eq!(crate::cat_helper::save_nudge(&h.app), crate::edition::SOLIDCAT, "old changes ask");
    h.app.preferences.cat_save_nudge = false;
    assert!(!crate::cat_helper::save_nudge(&h.app), "switched off");
    h.app.preferences.cat_save_nudge = true;
    h.app.session.mark_saved();
    assert!(!crate::cat_helper::save_nudge(&h.app), "saved");
    if crate::edition::SOLIDCAT {
        let mask = crate::cat_signals::current(&h.app)[14] as u32;
        assert_eq!(mask & crate::cat_signals::SAVE_NUDGE, 0);
        assert_eq!(mask, crate::cat_signals::mask_of(&h.app));
    }
}

#[test]
fn agent_cat_preference_accepts_only_contract_modes() {
    let mut h = harness();
    for mode in ["cat", "chase", "ignore"] {
        let r = h.call("ui.prefs", serde_json::json!({"cat_agent": mode}));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(h.app.preferences.cat_agent, mode);
    }
    let r = h.call("ui.prefs", serde_json::json!({"cat_agent": "other"}));
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(h.app.preferences.cat_agent, "ignore");
}

#[cfg(feature = "solidcat")]
#[test]
fn cat_chases_mouse_bundled_theme_resolves_pointer_and_companion() {
    let mut h = harness();
    h.app.preferences.theme = "cat-chases-mouse".into();
    let file = crate::prefs::active_theme_file(&h.app).expect("bundled theme is selectable");
    assert_eq!(file.name, "Cat Chases Mouse");
    let pointer = file.pointer.as_ref().unwrap();
    assert_eq!(pointer["hotspot"], serde_json::json!([3, 15]));
    assert_eq!(pointer["size"], 32);
    let bytes = crate::theme_files::pointer_png(pointer["image"].as_str().unwrap()).unwrap();
    assert_eq!(bytes, include_bytes!("../../../assets/solidcat/themes/mouse-32.png"));
    let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (32, 32));
    assert!(image.get_pixel(3, 15)[3] > 0, "hotspot is on the nose");
    assert!(file.agent_pointer.is_some());
    assert_eq!(file.cat.as_ref().unwrap()["agent"], "cat");
    assert_eq!(crate::cat_coat::agent_mode(&h.app), "cat");
    assert_eq!(crate::cat_coat::themed(&h.app, ID).name, "Default");
    assert!(h.app.preferences.cat_night_naps);
    apply(&mut h.app, false, Some(true));
    assert!(is_on(&h.app), "the default companion is enabled on a capable device");
    assert_eq!(h.app.preferences.overlay_shader, ANIMATED);
}

#[test]
fn an_unregistered_cat_leaves_the_harness_status_alone() {
    assert!(!crate::builtin_plugins::packages().iter().any(|package| package.id == ID));
    let mut h = Harness::new();
    assert!(h.app.status.is_none(), "an ordinary harness has no broken cat package");
    h.app.set_status("A device notice", false);
    sync(&mut h.app, &h.ctx);
    assert_eq!(h.app.status.as_ref().map(|status| status.0.as_str()), Some("A device notice"));
    assert!(h.app.cat_overlay.unreadable.is_none());
}

/// The cat's shader took down an OpenGL driver and Windows' software renderer, so it stays off on both.
#[test]
fn the_cat_stays_off_on_opengl_and_software_renderers() {
    use egui_wgpu::wgpu::{Backend, DeviceType};
    assert!(unsafe_kind(Backend::Gl, DeviceType::IntegratedGpu));
    assert!(unsafe_kind(Backend::Dx12, DeviceType::Cpu) && unsafe_kind(Backend::Vulkan, DeviceType::Cpu));
    for backend in [Backend::Dx12, Backend::Vulkan, Backend::Metal] {
        assert!(!unsafe_kind(backend, DeviceType::IntegratedGpu) && !unsafe_kind(backend, DeviceType::DiscreteGpu));
    }
}

/// The updater's test of this is skipped in SolidCat, which has no updater, but not what it's for: a
/// frame that reads egui's context inside its own read of it can stop the window for good.
#[cfg(feature = "solidcat")]
#[test]
fn solidcats_window_never_locks_its_context_inside_its_own_lock() {
    let ((), nested) = egui::Context::record_nested_locks(|| {
        let mut h = harness();
        h.frames(3);
        h.app.home.open = false;
        h.app.run("solid.box", serde_json::json!({"length":2,"width":3,"height":4})).unwrap();
        h.frames(3);
        for page in ["Plugins", "Interface", "Graphics"] {
            assert_eq!(h.call("ui.prefs", serde_json::json!({"open": page}))["ok"], true, "{page}");
            h.frames(2);
        }
    });
    assert!(nested.is_empty(), "{} nested context locks, the first:\n{}", nested.len(), nested.first().map_or("", String::as_str));
}
