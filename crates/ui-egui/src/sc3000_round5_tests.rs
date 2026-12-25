use super::*;
use crate::scenario::{Harness, rect_of};
use serde_json::json;

#[test]
fn local_agent_cycles_replies_and_refills_only_after_dismissal() {
    let mut s = Round5::default();
    for expected in [610, 250, 40, 0] {
        s.send("Please edit my design".into());
        assert_eq!(s.tokens(), expected);
    }
    assert_eq!(s.lines.len(), 8);
    s.send("Again".into());
    assert_eq!(s.lines.len(), 8);
    assert_eq!(s.queue.pop_front(), Some(Page::Out));
    s.active = Some(Page::Out);
    s.refill = true;
    s.active = Some(Page::Subscribed);
    assert_eq!(s.tokens(), 0);
    s.close();
    assert_eq!(s.tokens(), 1000);
    s.send("Again".into());
    assert_eq!(s.sent, 5);
}
#[test]
fn every_notice_button_and_escape_leave_the_design_untouched() {
    let mut h = Harness::new();
    h.app.home.open = false;
    h.app.preferences.language = "en".into();
    h.call("ui.resize", json!({"width":1600,"height":900}));
    let before = serde_json::to_value(&h.app.session.doc).unwrap();
    for (page, handles) in [
        (Page::Buy, vec!["sc3000_buy:buy", "sc3000_buy:close"]),
        (Page::Buy, vec!["sc3000_buy:continue"]),
        (Page::Help, vec!["sc3000_helploop:forum", "sc3000_helploop:help", "sc3000_helploop:close"]),
        (Page::Own, vec!["sc3000_agent:subscribe", "sc3000_agent:close"]),
        (Page::Own, vec!["sc3000_agent:keep"]),
        (Page::Out, vec!["sc3000_agent:upgrade", "sc3000_agent:close"]),
        (Page::Out, vec!["sc3000_agent:later"]),
    ] {
        h.app.help.sc3000_round5.active = Some(page);
        h.frames(2);
        for handle in handles {
            assert!(rect_of(handle).is_some(), "{handle}");
            h.step(&json!({"click":{"handle":handle}})).unwrap();
            h.frames(2);
        }
        assert!(h.app.help.sc3000_round5.active.is_none());
    }
    // The window host and explicit key check share the same dismissal path.
    for page in [Page::Buy, Page::Bought, Page::Help, Page::Forum, Page::Own, Page::Out, Page::Subscribed] {
        h.app.help.sc3000_round5.active = Some(page);
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        // No renderer here: the font atlas upload is not needed.
        ctx.run_ui(input, |ui| show(&mut h.app, ui.ctx())).textures_delta.clear();
        assert!(h.app.help.sc3000_round5.active.is_none());
    }
    assert_eq!(serde_json::to_value(&h.app.session.doc).unwrap(), before);
}
#[test]
fn help_visits_and_queued_opens_are_session_only() {
    let mut s = Round5::default();
    s.request(Page::Buy);
    s.request(Page::Buy);
    assert_eq!(s.queue.len(), 2);
    for i in 1..=12 {
        s.next_help(if i % 2 == 0 { Page::Help } else { Page::Forum });
        assert_eq!(s.visited, i);
    }
    s.close();
    assert_eq!(s.visited, 12);
    assert_eq!(Round5::default().visited, 0);
}
#[test]
fn every_round5_string_exists_in_both_languages() {
    let catalog: serde_json::Value = serde_json::from_str(include_str!("../../../assets/locales/pending/sc3000-round5.json")).unwrap();
    let en = catalog["en"].as_object().unwrap();
    let de = catalog["de"].as_object().unwrap();
    assert_eq!(en.len(), de.len());
    for key in en.keys() {
        assert!(!de[key].as_str().unwrap().is_empty(), "{key}");
    }
}

#[test]
fn english_lists_use_serial_commas() {
    for conj in ["and", "or"] {
        assert_eq!(super::english_list(&[] as &[&str], conj), "");
        assert_eq!(super::english_list(&["one"], conj), "one");
        assert_eq!(super::english_list(&["one", "two"], conj), format!("one {conj} two"));
        assert_eq!(super::english_list(&["one", "two", "three"], conj), format!("one, two, {conj} three"));
        assert_eq!(super::english_list(&["one", "two", "three", "four"], conj), format!("one, two, three, {conj} four"));
    }
}

#[test]
fn the_agent_opens_from_help_even_when_its_panel_is_folded_or_closed() {
    let mut h = Harness::new();
    h.app.home.open = false;
    h.app.preferences.language = "en".into();
    h.app.preferences.agent_chat_popped = false;
    h.call("ui.resize", json!({"width":1600,"height":900}));
    h.frames(3);
    let ctx = h.ctx.clone();
    crate::help::run(&mut h.app, &ctx, "round5_agent");
    h.frames(3);
    assert!(rect_of("sc3000_agent:input").is_some(), "Help opens the agent's panel");
    h.app.run_panel_command("panel.collapse", &json!({"target":{"type":"instance","id":"assistant"},"collapsed":true})).unwrap();
    h.frames(3);
    assert!(rect_of("sc3000_agent:input").is_none(), "the panel is folded");
    crate::help::run(&mut h.app, &ctx, "round5_agent");
    h.frames(3);
    assert!(rect_of("sc3000_agent:input").is_some(), "Help unfolds it");
    crate::help::run(&mut h.app, &ctx, "round5_agent");
    h.frames(3);
    assert!(rect_of("sc3000_agent:input").is_some(), "Help never hides an open agent");
    crate::agent_chat::toggle(&mut h.app);
    h.frames(3);
    assert!(rect_of("sc3000_agent:input").is_none(), "the toolbar's button closes it");
}

#[test]
fn new_chat_clears_the_conversation_and_keeps_the_meter() {
    let mut h = Harness::new();
    h.app.help.sc3000_round5.send("Make it lighter".into());
    h.app.help.sc3000_round5.input = "half a sentence".into();
    crate::agent_chat::request_new_chat(&mut h.app);
    let agent = &h.app.help.sc3000_round5;
    assert!(agent.lines.is_empty() && agent.input.is_empty());
    assert_eq!(agent.tokens(), 610, "a new chat is no free refill");
}

#[test]
fn messages_name_this_build() {
    assert_eq!(crate::product_text("About SolidCraft"), "About SolidCraft 3000");
    assert_eq!(crate::product_text("SolidCraft 3000"), "SolidCraft 3000", "named once");
    assert_eq!(crate::product_text("Start"), "Start");
    let _language = solidcraft_ui_text::scope("en");
    let mut h = Harness::new();
    h.app.preferences.language = "en".into();
    h.app.home.open = false;
    h.app.help.about = true;
    h.frames(3);
    assert!(h.widget("About SolidCraft 3000").is_some(), "the About window's title");
}

#[test]
fn the_pages_note_and_the_watermark_cover_nothing() {
    let mut h = Harness::new();
    h.app.home.open = false;
    // The back-up note shows only while there is something to save.
    h.app.run("solid.box", json!({"length": 40, "width": 30, "height": 20})).expect("a box");
    let buttons = |h: &Harness| -> Vec<egui::Rect> {
        assert!(!crate::scenario::handles("history:").is_empty(), "the History bar has its buttons");
        along_the_bottom(&h.app)
    };
    for (width, height) in [(1600, 900), (1280, 800), (700, 900), (420, 900)] {
        h.call("ui.resize", json!({"width":width,"height":height}));
        for nag in [false, true] {
            h.app.help.sc3000_round5.note = Some(egui::vec2(380.0, 62.0));
            h.app.help.sc3000_account.show_nag(nag);
            h.frames(4);
            assert_eq!(h.app.help.sc3000_account.nag_rect().is_some(), nag, "the back-up note at {width}");
            let view = h.app.viewport.layout.as_ref().unwrap().viewport;
            let (note, watermark) = (note_rect(&h.app).unwrap(), rect_of("sc3000_watermark").unwrap());
            for (what, rect) in [("the note", note), ("the watermark", watermark)] {
                assert!(view.contains_rect(rect), "{what} at {width}: {rect:?} in {view:?}");
                for button in buttons(&h) {
                    assert!(!rect.intersects(button), "{what} at {width}, nag {nag}: {rect:?} covers {button:?}");
                }
            }
            assert!(!note.intersects(watermark), "{width}, nag {nag}: {note:?} and {watermark:?}");
            assert!((note_lift(&h.app) - (view.bottom() - 8.0 - note.bottom())).abs() < 0.01);
            if width == 1600 {
                let usual = view.right_bottom() - egui::vec2(16.0, 80.0) + WATERMARK_PAD;
                assert!(watermark.right_bottom().distance(usual) < 0.01, "its usual place where there is room: {watermark:?}");
            }
        }
    }
    h.app.home.open = true;
    assert_eq!(note_lift(&h.app), 0.0, "the start page has no such bars");
}

#[test]
fn a_rect_moves_up_past_everything_in_its_way_and_no_further() {
    let rect = |top: f32, bottom: f32, left: f32| egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(left + 100.0, bottom));
    let (low, high, beside) = (rect(80.0, 100.0, 0.0), rect(50.0, 75.0, 50.0), rect(0.0, 100.0, 300.0));
    // In either order; what is beside it doesn't count.
    for others in [[low, high, beside], [beside, high, low]] {
        assert_eq!(above(rect(70.0, 90.0, 0.0), &others), rect(22.0, 42.0, 0.0));
    }
    assert_eq!(above(rect(10.0, 30.0, 0.0), &[low, high]), rect(10.0, 30.0, 0.0));
}

#[test]
fn the_watermark_wraps_inside_a_narrow_view() {
    for view in [1600.0_f32, 900.0, 240.0] {
        let backing = watermark_wrap(view) + 2.0 * WATERMARK_PAD.x;
        assert!(backing <= view - 32.0 + 0.01, "{view}: the backing keeps its margins");
    }
}
