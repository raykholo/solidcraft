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
        let _ = ctx.run_pass(input, |ctx| show(&mut h.app, ctx));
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
fn watermark_lines_stay_inside_the_view_and_wrap_when_narrow() {
    // 7 px per character, 15 px per row: a stand-in for the 12 px font.
    let size = |text: String, wrap: f32| {
        let width = text.chars().count() as f32 * 7.0;
        let rows = (width / wrap).ceil().max(1.0);
        egui::vec2(width.min(wrap), rows * 15.0)
    };
    for view in [1600.0_f32, 900.0, 240.0] {
        let corner = egui::pos2(view - 16.0, 600.0);
        let r = super::watermark_rects(view, corner, size);
        assert!(r.backing.right() <= view - 8.0 + 0.01, "{view}: backing ends inside the view");
        assert!(r.backing.left() >= 0.0, "{view}: backing starts inside the view");
        assert!((r.note.right() - corner.x).abs() < 0.01 && (r.title.right() - corner.x).abs() < 0.01, "{view}: right-aligned");
        assert!(r.title.bottom() <= r.note.top(), "{view}: title above the note");
        assert!(r.backing.contains_rect(r.title) && r.backing.contains_rect(r.note), "{view}: backing covers both");
    }
}
