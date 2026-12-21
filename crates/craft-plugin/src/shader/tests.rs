use super::*;
use serde_json::json;

fn background(textures: &[&str]) -> Shader {
    Shader {
        id: "dusk".into(),
        name: "Dusk".into(),
        kind: ShaderKind::Background,
        source: "dusk.wgsl".into(),
        textures: textures.iter().map(|t| ShaderTexture { name: (*t).into(), file: Some(format!("{t}.png")), choose: None }).collect(),
        animated: false,
        settings: Vec::new(),
        blur: None,
        sprites: None,
        atlas: None,
        palette: false,
        mask: None,
        idle_turn: false,
        depth: false,
        state: None,
    }
}

/// An animated background with a `width` by `height` state grid.
fn stateful(width: u32, height: u32) -> Shader {
    Shader { animated: true, state: Some(ShaderState { width, height }), ..background(&[]) }
}

/// A state shader: the code of the trails example in docs/plugin-examples (a shared crate's tests
/// may not read files outside the crate; the engine tests the example itself).
const TRAILS: &str = r"fn state(px: ScStatePixel) -> vec4<f32> {
    let fade = textureLoad(sc_state_prev, vec2<i32>(px.texel), 0).r * 0.97;
    let spot = vec2<f32>(0.5 + 0.3 * cos(sc.frame * 0.05), 0.5 + 0.3 * sin(sc.frame * 0.05));
    return vec4<f32>(max(fade, 1.0 - smoothstep(0.02, 0.05, distance(px.uv, spot))), 0.0, 0.0, 1.0);
}

fn background(px: ScPixel) -> vec4<f32> {
    let trail = textureLoad(sc_state, vec2<i32>(px.uv * sc.state_size), 0).r;
    return vec4<f32>(mix(sc.bottom.rgb, sc.accent.rgb, trail), 1.0);
}
";

/// A state's `fn state` must be there with the grid, and a grid needs no state of its own
/// otherwise; both sides of the manifest are checked.
#[test]
fn a_state_grid_needs_fn_state_and_fn_state_needs_a_grid() {
    let shader = stateful(64, 64);
    assert!(reason(compile(&shader, GRADIENT).unwrap_err()).contains("fn state"));
    compile(&shader, TRAILS).unwrap();
    let plain = reason(compile(&background(&[]), TRAILS).unwrap_err());
    assert!(plain.contains("no state grid"), "{plain}");
}

#[test]
fn a_state_grid_is_animated_and_sized_within_1024() {
    validate(&[stateful(64, 64)]).unwrap();
    validate(&[stateful(1024, 1)]).unwrap();
    for (width, height) in [(0, 64), (64, 0), (1025, 64), (64, 1025)] {
        assert!(validate(&[stateful(width, height)]).is_err(), "{width}x{height}");
    }
    let still = Shader { animated: false, ..stateful(64, 64) };
    assert!(validate(&[still]).is_err(), "a state needs animated");
}

#[test]
fn the_state_grid_wires_its_two_bindings_and_its_entry_point() {
    let compiled = compile(&stateful(64, 64), TRAILS).unwrap();
    assert!(compiled.wgsl.contains("fn sc_state_fragment"), "{}", compiled.wgsl);
    assert!(compiled.wgsl.contains("@binding(7)") && compiled.wgsl.contains("@binding(8)"), "{}", compiled.wgsl);
    naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    // Without a grid the host declares none of it.
    let plain = compile(&background(&[]), GRADIENT).unwrap();
    assert!(!plain.wgsl.contains("sc_state"), "{}", plain.wgsl);
}

/// With a grid the `sc_state*` names are the host's, so a shader cannot declare them itself.
#[test]
fn sc_state_names_are_reserved() {
    assert!(compile(&stateful(64, 64), &format!("var<private> sc_state_prev: f32 = 1.0;\n{TRAILS}")).is_err());
    let function = format!("fn sc_state_help() -> f32 {{ return 1.0; }}\n{TRAILS}");
    assert!(compile(&stateful(64, 64), &function).is_err());
    let binding = format!("@group(0) @binding(9) var sc_state_other: texture_2d<f32>;\n{TRAILS}");
    assert!(compile(&stateful(64, 64), &binding).is_err());
}

/// The state step is budgeted like the background: its loops and calls spend the same budget.
#[test]
fn the_state_step_spends_the_loop_budget_too() {
    let plain = compile(&stateful(64, 64), TRAILS).unwrap();
    let looped = TRAILS.replace("    let fade", "    loop { }\n    let fade");
    let compiled = compile(&stateful(64, 64), &looped).unwrap();
    assert!(compiled.wgsl.matches("sc_loop_budget").count() > plain.wgsl.matches("sc_loop_budget").count(), "the loop in fn state spends the budget");
}

/// A state entry point of the plugin's own is refused, and so is a second fn state.
#[test]
fn a_state_shader_brings_no_entry_points_of_its_own() {
    let entry = format!("{TRAILS}@fragment fn sc_state_mine() -> @location(0) vec4<f32> {{ return vec4<f32>(1.0); }}\n");
    assert!(reason(compile(&stateful(64, 64), &entry).unwrap_err()).contains("entry point"));
    assert!(compile(&stateful(64, 64), &format!("{TRAILS}fn state(px: ScStatePixel) -> vec4<f32> {{ return vec4<f32>(0.0); }}\n")).is_err());
}

const GRADIENT: &str = "fn background(px: ScPixel) -> vec4<f32> {\n    return mix(sc.bottom, sc.top, 0.5 + 0.5 * px.ray.z);\n}\n";

fn reason(error: HostError) -> String {
    match error {
        HostError::InvalidManifest { reason, .. } => reason,
        other => panic!("not a manifest refusal: {other:?}"),
    }
}

#[test]
fn a_plain_background_compiles_into_one_module_with_the_host_entry_points() {
    let compiled = compile(&background(&[]), GRADIENT).unwrap();
    assert!(compiled.wgsl.contains("fn sc_vertex") && compiled.wgsl.contains("fn sc_fragment"), "{}", compiled.wgsl);
    assert!(compiled.wgsl.contains("fn background"));
    // What the host hands the GPU parses again: the writer's output is valid WGSL.
    naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
}

#[test]
fn declared_textures_are_bound_after_the_samplers_and_sampled_by_name() {
    let source = "fn background(px: ScPixel) -> vec4<f32> {\n    let a = textureSample(sky, sc_repeat, px.uv);\n    let b = textureSample(stars, sc_clamp, px.uv);\n    return a + b;\n}\n";
    let compiled = compile(&background(&["sky", "stars"]), source).unwrap();
    assert!(compiled.wgsl.contains("@binding(3)") && compiled.wgsl.contains("@binding(4)"), "{}", compiled.wgsl);
    let undeclared = reason(compile(&background(&["sky"]), source).unwrap_err());
    assert!(undeclared.contains("line 3"), "{undeclared}");
}

#[test]
fn an_error_names_the_plugin_file_and_its_own_line() {
    let broken = "fn background(px: ScPixel) -> vec4<f32> {\n    let x = 1.0;\n    return vec4<f32>(x, x, x);\n}\n";
    let error = reason(compile(&background(&[]), broken).unwrap_err());
    assert!(error.starts_with("dusk.wgsl: line 3"), "{error}");
}

#[test]
fn a_shader_brings_no_entry_points_bindings_or_overrides_of_its_own() {
    let entry = format!("{GRADIENT}@fragment fn mine() -> @location(0) vec4<f32> {{ return vec4<f32>(1.0); }}\n");
    assert!(reason(compile(&background(&[]), &entry).unwrap_err()).contains("entry point"));
    let storage = format!("{GRADIENT}@group(1) @binding(0) var<storage, read_write> leak: array<u32>;\n");
    assert!(reason(compile(&background(&[]), &storage).unwrap_err()).contains("resource `leak`"));
    let uniform = format!("{GRADIENT}@group(0) @binding(9) var<uniform> other: vec4<f32>;\n");
    assert!(reason(compile(&background(&[]), &uniform).unwrap_err()).contains("resource `other`"));
    let over = format!("override strength: f32 = 1.0;\n{GRADIENT}");
    assert!(reason(compile(&background(&[]), &over).unwrap_err()).contains("override"));
    compile(&background(&[]), &format!("var<private> seed: u32 = 7u;\n{GRADIENT}")).unwrap();
}

#[test]
fn a_shader_without_background_or_over_the_size_limit_is_refused() {
    let none = "fn other(px: ScPixel) -> vec4<f32> { return sc.top; }\n";
    assert!(reason(compile(&background(&[]), none).unwrap_err()).contains("fn background"));
    let big = format!("{GRADIENT}//{}\n", "x".repeat(MAX_SOURCE_BYTES));
    assert!(reason(compile(&background(&[]), &big).unwrap_err()).contains("larger than 64 KiB"));
}

#[test]
fn the_host_names_cannot_be_redefined() {
    let clash = format!("struct ScHost {{ x: f32 }}\n{GRADIENT}");
    assert!(compile(&background(&[]), &clash).is_err());
    let sampler = format!("var<private> sc_clamp: f32 = 1.0;\n{GRADIENT}");
    assert!(compile(&background(&[]), &sampler).is_err());
}

/// Every loop, `for`, `while` and `loop`, nested or in a called function, starts by checking and
/// spending the one per-pixel budget, so an endless loop ends.
#[test]
fn every_loop_spends_one_shared_budget() {
    let source = "fn spin(n: f32) -> f32 {\n    var t = n;\n    loop { t = t + 1.0; }\n    return t;\n}\nfn background(px: ScPixel) -> vec4<f32> {\n    var s = 0.0;\n    for (var i = 0; i < 100000; i++) {\n        var j = 0;\n        while (j >= 0) { s += 0.001; j++; }\n    }\n    return vec4<f32>(spin(s));\n}\n";
    let compiled = compile(&background(&[]), source).unwrap();
    // Three loops, and the plugin's two functions (spin and background).
    assert_eq!(compiled.wgsl.matches("sc_loop_budget = (").count(), 3 + 2, "{}", compiled.wgsl);
    assert!(compiled.wgsl.contains(&format!("sc_loop_budget: u32 = {LOOP_BUDGET}u")), "{}", compiled.wgsl);
}

/// Sampling with derivatives (textureSample) in a loop is refused by uniformity analysis once the
/// loop can end early; textureSampleLevel works there.
#[test]
fn a_texture_sampled_in_a_loop_uses_an_explicit_level() {
    let source = "fn background(px: ScPixel) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    for (var i = 0; i < 4; i++) {\n        c += textureSampleLevel(sky, sc_clamp, px.uv + vec2<f32>(f32(i) * 0.01, 0.0), 0.0);\n    }\n    return c * 0.25;\n}\n";
    compile(&background(&["sky"]), source).unwrap();
}

#[test]
fn the_manifest_list_checks_ids_files_and_texture_names() {
    validate(&[background(&["sky"])]).unwrap();
    let mut twice = vec![background(&[]), background(&[])];
    assert!(validate(&twice).is_err());
    twice[1].id = "night".into();
    validate(&twice).unwrap();
    for (source, ok) in [("dusk.wgsl", true), ("../dusk.wgsl", false), ("dir/dusk.wgsl", false), ("Dusk.wgsl", false), ("dusk.glsl", false)] {
        let mut shader = background(&[]);
        shader.source = source.into();
        assert_eq!(validate(&[shader]).is_ok(), ok, "{source}");
    }
    for (name, ok) in [("sky", true), ("city_2", true), ("sc_sky", false), ("sc", false), ("2sky", false), ("Sky", false), ("background", false)] {
        assert_eq!(validate(&[background(&[name])]).is_ok(), ok, "{name}");
    }
    let mut picture = background(&["sky"]);
    picture.textures[0].file = Some("sky.exe".into());
    assert!(validate(&[picture]).is_err());
    assert!(validate(&[background(&["a", "b", "c", "d", "e"])]).is_err());
    let many: Vec<Shader> = (0..=MAX_SHADERS)
        .map(|i| {
            let mut s = background(&[]);
            s.id = format!("s{i}");
            s
        })
        .collect();
    assert!(validate(&many).is_err());
}

#[test]
fn the_host_uniform_size_matches_the_prelude() {
    let module = naga::front::wgsl::parse_str(&format!("{GRADIENT}\n{}", PRELUDE.replace("{textures}", "").replace("{state}", ""))).unwrap();
    let (_, host) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ScHost")).unwrap();
    let naga::TypeInner::Struct { span, .. } = host.inner else { panic!("ScHost is a struct") };
    assert_eq!(span as usize, HOST_UNIFORM_BYTES);
}

fn manifest(value: serde_json::Value) -> crate::Result<crate::Manifest> {
    crate::parse_manifest(value.to_string().as_bytes(), "sky")
}

#[test]
fn a_manifest_with_shaders_needs_the_capability_and_may_have_no_runtime() {
    let shaders = json!([{"id": "dusk", "name": "Dusk", "kind": "background", "source": "dusk.wgsl", "animated": true}]);
    let plugin = manifest(json!({"id": "sky", "name": "Sky", "version": "1.0.0", "capabilities": ["shaders@0.1"], "shaders": shaders})).unwrap();
    assert!(plugin.runtime.is_none());
    assert!(plugin.shaders[0].animated);
    let missing = manifest(json!({"id": "sky", "name": "Sky", "version": "1.0.0", "shaders": shaders})).unwrap_err();
    assert!(missing.to_string().contains("shaders@0.1"), "{missing}");
    let newer = manifest(json!({"id": "sky", "name": "Sky", "version": "1.0.0", "capabilities": ["shaders@0.4"], "shaders": shaders})).unwrap_err();
    assert!(matches!(newer, HostError::UnsupportedCapability { .. }), "{newer:?}");
    let unknown_kind = json!([{"id": "dusk", "name": "Dusk", "kind": "panel", "source": "dusk.wgsl"}]);
    assert!(manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.1"], "shaders": unknown_kind})).is_err());
}

/// A 0.41 manifest (commands@0.1 alone) reads and serializes as before.
#[test]
fn a_commands_only_manifest_is_unchanged() {
    let text = json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["commands@0.1"], "runtime": {
        "module": "sky.wasm", "entries": ["make"], "commands": ["solid.box"]
    }});
    let plugin = manifest(text).unwrap();
    assert!(plugin.shaders.is_empty());
    assert!(serde_json::to_value(&plugin).unwrap().get("shaders").is_none());
}

/// 2^20 calls and no loop: every plugin function spends one, and returns zero once it is gone.
#[test]
fn calls_that_fan_out_spend_the_budget_too() {
    let mut source = String::from("fn f0(x: f32) -> f32 { return x + 1.0; }\n");
    for i in 1..20 {
        source.push_str(&format!("fn f{i}(x: f32) -> f32 {{ return f{}(x) + f{}(x); }}\n", i - 1, i - 1));
    }
    source.push_str("fn background(px: ScPixel) -> vec4<f32> { return vec4<f32>(f19(px.uv.x)); }\n");
    let compiled = compile(&background(&[]), &source).unwrap();
    // 20 chain functions and background.
    assert_eq!(compiled.wgsl.matches("sc_loop_budget = (").count(), 21, "{}", compiled.wgsl);
    assert!(compiled.wgsl.contains("return f32();"), "a spent call returns zero: {}", compiled.wgsl);
}

/// Alpha below 1 is premultiplied on the screen's (sRGB) values, as egui blends.
#[test]
fn alpha_is_premultiplied_in_gamma_space() {
    let compiled = compile(&background(&[]), GRADIENT).unwrap();
    assert!(compiled.wgsl.contains("= sc_encode(colour.xyz);") && !compiled.wgsl.contains("sc_decode"), "{}", compiled.wgsl);
}

/// A pixel that used up the budget still gets encoded, so a capped loop ends instead of drawing black.
#[test]
fn host_functions_do_not_spend_the_budget() {
    let source = "fn background(px: ScPixel) -> vec4<f32> {\n    loop { }\n    return vec4<f32>(1.0);\n}\n";
    let compiled = compile(&background(&[]), source).unwrap();
    let start = compiled.wgsl.find("fn sc_encode(").expect("sc_encode in the output");
    let body = &compiled.wgsl[start..];
    let body = &body[..body.find("\n}\n").expect("end of sc_encode")];
    assert!(!body.contains("sc_loop_budget"), "sc_encode spends the budget: {body}");
}

/// So the fan-out above cannot dodge the call budget by taking a host-looking name.
#[test]
fn plugin_functions_named_like_the_host_are_refused() {
    let mut source = String::from("fn sc_f0(x: f32) -> f32 { return x + 1.0; }\n");
    for i in 1..20 {
        source.push_str(&format!("fn sc_f{i}(x: f32) -> f32 {{ return sc_f{}(x) + sc_f{}(x); }}\n", i - 1, i - 1));
    }
    source.push_str("fn background(px: ScPixel) -> vec4<f32> { return vec4<f32>(sc_f19(px.uv.x)); }\n");
    let error = reason(compile(&background(&[]), &source).unwrap_err());
    assert!(error.contains("`sc_f0`") && error.contains("sc_"), "{error}");
}

/// WGSL allows comments between tokens: `background` is found by the parser, not by the text.
#[test]
fn background_is_found_with_comments_between_its_tokens() {
    let source = "fn /* sky */ background(px: ScPixel) -> vec4<f32> { return sc.top; }
";
    assert!(compile(&background(&[]), source).is_ok());
    let commented_out = "// fn background(px: ScPixel) -> vec4<f32> { return sc.top; }
fn sky() {}
";
    assert!(reason(compile(&background(&[]), commented_out).unwrap_err()).contains("fn background"));
}

fn tint_shader() -> Shader {
    Shader { kind: ShaderKind::Tint, id: "amber".into(), source: "amber.wgsl".into(), ..background(&[]) }
}

const AMBER: &str =
    "fn tint(r: ScRegion) -> vec4<f32> {\n    if r.kind == SC_ICON { return vec4<f32>(1.0, 0.5, 0.1, r.enabled); }\n    return vec4<f32>(0.0);\n}\n";

#[test]
fn a_tint_compiles_into_one_compute_module_and_needs_its_function() {
    let compiled = compile(&tint_shader(), AMBER).unwrap();
    assert!(compiled.wgsl.contains("fn sc_tint_main") && compiled.wgsl.contains("@compute"), "{}", compiled.wgsl);
    assert!(!compiled.wgsl.contains("fn sc_fragment"), "a tint has no fragment stage");
    naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    let none = reason(compile(&tint_shader(), GRADIENT).unwrap_err());
    assert!(none.contains("fn tint(r: ScRegion)"), "{none}");
    assert!(compile(&background(&[]), AMBER).is_err(), "a background has no ScRegion and needs its own function");
}

#[test]
fn a_tint_spends_the_loop_budget_and_reads_only_what_the_host_binds() {
    let spin = "fn tint(r: ScRegion) -> vec4<f32> {\n    var x = 0.0;\n    loop { x += r.rect.x; }\n    return vec4<f32>(x);\n}\n";
    let compiled = compile(&tint_shader(), spin).unwrap();
    assert_eq!(compiled.wgsl.matches("sc_loop_budget = (").count(), 1 + 1, "{}", compiled.wgsl);
    let leak = format!("{AMBER}@group(2) @binding(0) var<storage, read_write> leak: array<u32>;\n");
    assert!(reason(compile(&tint_shader(), &leak).unwrap_err()).contains("resource `leak`"));
    let entry = format!("{AMBER}@compute @workgroup_size(1) fn mine() {{}}\n");
    assert!(reason(compile(&tint_shader(), &entry).unwrap_err()).contains("entry point"));
    // A background has no region list to read.
    let reads = "fn background(px: ScPixel) -> vec4<f32> { return sc_regions[0].base; }\n";
    assert!(compile(&background(&[]), reads).is_err());
}

#[test]
fn a_tint_cannot_touch_the_region_list_or_other_answers() {
    let write = "fn tint(r: ScRegion) -> vec4<f32> {
    sc_tints[0] = vec4<f32>(1.0);
    return vec4<f32>(0.0);
}
";
    let error = reason(compile(&tint_shader(), write).unwrap_err());
    assert!(error.contains("line 2") && error.contains("`sc_tints`"), "{error}");
    let read = "fn other() -> vec4<f32> { return sc_regions[3].base; }
fn tint(r: ScRegion) -> vec4<f32> { return other(); }
";
    let error = reason(compile(&tint_shader(), read).unwrap_err());
    assert!(error.contains("line 1") && error.contains("`sc_regions`"), "{error}");
}

#[test]
fn the_tint_region_is_the_size_the_host_writes() {
    let module = naga::front::wgsl::parse_str(&format!("{AMBER}\n{}", TINT_PRELUDE.replace("{textures}", ""))).unwrap();
    let (_, region) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ScRegion")).unwrap();
    let naga::TypeInner::Struct { span, .. } = region.inner else { panic!("ScRegion is a struct") };
    assert_eq!(span as usize, TINT_REGION_BYTES);
}

#[test]
fn a_tint_or_settings_need_shaders_0_2_and_0_1_plugins_still_install() {
    let shaders = json!([{"id": "amber", "name": "Amber", "kind": "tint", "source": "amber.wgsl"}]);
    let plugin = manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.2"], "shaders": shaders})).unwrap();
    assert_eq!(plugin.shaders[0].kind, ShaderKind::Tint);
    let old = manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.1"], "shaders": shaders})).unwrap_err();
    assert!(old.to_string().contains("shaders@0.2"), "{old}");
    let dusk = json!([{"id": "dusk", "name": "Dusk", "kind": "background", "source": "dusk.wgsl"}]);
    manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.1"], "shaders": dusk})).unwrap();
    manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.2"], "shaders": dusk})).unwrap();
    let slider = json!([{"id": "dusk", "name": "Dusk", "kind": "background", "source": "dusk.wgsl",
        "settings": [{"id": "glow", "name": "Glow", "min": 0, "max": 1, "default": 0.5}]}]);
    assert!(manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.1"], "shaders": slider})).is_err());
    manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.2"], "shaders": slider})).unwrap();
}

#[test]
fn settings_are_checked_and_read_within_their_range() {
    let setting = |id: &str, min: f32, max: f32, default: f32| ShaderSetting { id: id.into(), name: id.into(), min, max, default };
    let mut shader = background(&[]);
    shader.settings = vec![setting("length", 300.0, 8000.0, 2400.0), setting("speed", 10.0, 1500.0, 150.0)];
    validate(std::slice::from_ref(&shader)).unwrap();
    let values = shader.setting_values(|id| match id {
        "length" => Some(99999.0),
        _ => None,
    });
    assert_eq!(values, [8000.0, 150.0, 0.0, 0.0], "clamped, defaulted, zero past the last");
    assert_eq!(shader.setting_values(|_| Some(f32::NAN))[0], 2400.0);
    for bad in [setting("a", 1.0, 1.0, 1.0), setting("a", 0.0, 1.0, 2.0), setting("A", 0.0, 1.0, 0.5), setting("a", f32::NAN, 1.0, 0.5)] {
        let mut s = background(&[]);
        s.settings = vec![bad.clone()];
        assert!(validate(&[s]).is_err(), "{bad:?}");
    }
    let mut twice = background(&[]);
    twice.settings = vec![setting("a", 0.0, 1.0, 0.5), setting("a", 0.0, 1.0, 0.5)];
    assert!(validate(&[twice]).is_err());
    let mut many = background(&[]);
    many.settings = (0..5).map(|i| setting(&format!("s{i}"), 0.0, 1.0, 0.5)).collect();
    assert!(validate(&[many]).is_err());
}

fn panel(textures: &[&str]) -> Shader {
    Shader { id: "frost".into(), name: "Frost".into(), kind: ShaderKind::Panel, source: "frost.wgsl".into(), ..background(textures) }
}

const FROST: &str = "fn panel(px: ScPanel) -> vec4<f32> {\n    let rim = smoothstep(-1.5, 0.0, px.edge);\n    let c = mix(sc_blurred(px.position).rgb, vec3<f32>(1.0), 0.2 * sc.settings.x + 0.3 * rim);\n    return vec4<f32>(mix(c, sc_backdrop(px.position).rgb, px.hovered * 0.1), 1.0);\n}\n";

#[test]
fn a_panel_shader_compiles_with_the_panel_entry_points_and_binds_what_the_host_lays_out() {
    let source = FROST.replace("1.0);\n}", "1.0) + 0.0 * textureSampleLevel(grain, sc_repeat, px.uv, 0.0);\n}");
    let compiled = compile(&panel(&["grain"]), &source).unwrap();
    assert!(compiled.wgsl.contains("fn sc_fragment") && compiled.wgsl.contains("fn panel"), "{}", compiled.wgsl);
    naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    assert_eq!(
        compiled.bindings,
        vec![
            (0, Resource::Uniform(HOST_UNIFORM_BYTES as u64)),
            (1, Resource::Sampler),
            (2, Resource::Sampler),
            (FIRST_TEXTURE_BINDING, Resource::Texture),
            (PANEL_RECT_BINDING, Resource::Uniform(PANEL_RECT_UNIFORM_BYTES as u64)),
            (PANEL_RECT_BINDING + 1, Resource::Texture),
            (PANEL_RECT_BINDING + 2, Resource::Texture),
        ]
    );
}

#[test]
fn a_panel_shader_needs_panel_and_cannot_take_the_hosts_names() {
    let none = "fn background(px: ScPixel) -> vec4<f32> { return vec4<f32>(1.0); }\n";
    assert!(reason(compile(&panel(&[]), none).unwrap_err()).contains("fn panel(px: ScPanel)"));
    let own = format!("{FROST}fn sc_backdrop(p: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(0.0); }}\n");
    assert!(compile(&panel(&[]), &own).is_err(), "redefining a host helper is refused");
    let encode = format!("{FROST}fn sc_encode(c: vec3<f32>) -> vec3<f32> {{ return c; }}\n");
    assert!(reason(compile(&panel(&[]), &encode).unwrap_err()).contains("sc_encode"), "a background's helper is not a panel's");
    let bound = format!("@group(0) @binding(12) var<uniform> mine: vec4<f32>;\n{FROST}");
    assert!(reason(compile(&panel(&[]), &bound).unwrap_err()).contains("resource `mine`"));
    let reserved = ShaderTexture { name: "panel".into(), file: Some("p.png".into()), choose: None };
    assert!(validate(&[Shader { textures: vec![reserved], ..panel(&[]) }]).is_err(), "panel is a reserved texture name");
}

#[test]
fn the_panel_uniform_sizes_match_the_prelude() {
    let module = naga::front::wgsl::parse_str(&format!("{FROST}\n{}", PANEL_PRELUDE.replace("{textures}", ""))).unwrap();
    let size = |name: &str| {
        let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some(name)).unwrap();
        let naga::TypeInner::Struct { span, .. } = ty.inner else { panic!("{name} is a struct") };
        span as usize
    };
    assert_eq!((size("ScHost"), size("ScPanelRect")), (HOST_UNIFORM_BYTES, PANEL_RECT_UNIFORM_BYTES));
}

#[test]
fn blur_belongs_to_panel_shaders_within_range() {
    validate(&[Shader { blur: Some(14.0), ..panel(&[]) }]).unwrap();
    assert_eq!((Shader { blur: Some(14.0), ..panel(&[]) }.blur_radius(), panel(&[]).blur_radius()), (14.0, DEFAULT_BLUR));
    for bad in [Shader { blur: Some(0.0), ..panel(&[]) }, Shader { blur: Some(61.0), ..panel(&[]) }, Shader { blur: Some(10.0), ..background(&[]) }] {
        assert!(validate(std::slice::from_ref(&bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn a_panel_shader_needs_shaders_0_2() {
    let shaders = json!([{"id": "frost", "name": "Frost", "kind": "panel", "source": "frost.wgsl", "blur": 14,
        "settings": [{"id": "tint", "name": "Tint", "min": 0, "max": 1, "default": 0.3}]}]);
    let plugin = manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.2"], "shaders": shaders})).unwrap();
    assert_eq!((plugin.shaders[0].kind, plugin.shaders[0].blur), (ShaderKind::Panel, Some(14.0)));
    let old = manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.1"], "shaders": shaders})).unwrap_err();
    assert!(old.to_string().contains("shaders@0.2"), "{old}");
}

fn chosen(name: &str, file: Option<&str>, choose: Option<&str>) -> ShaderTexture {
    ShaderTexture { name: name.into(), file: file.map(str::to_owned), choose: choose.map(str::to_owned) }
}

fn with_texture(texture: ShaderTexture) -> Vec<Shader> {
    let mut shader = background(&[]);
    shader.textures = vec![texture];
    vec![shader]
}

/// A texture needs a shipped file, a label the person picks it by, or both; the label is 1..40
/// printable characters.
#[test]
fn a_chosen_texture_needs_a_label_or_a_file_and_a_short_label() {
    validate(&with_texture(chosen("picture", None, Some("Picture")))).unwrap();
    validate(&with_texture(chosen("picture", Some("default.png"), Some("Picture")))).unwrap();
    validate(&with_texture(chosen("picture", Some("default.png"), None))).unwrap();
    let neither = validate(&with_texture(chosen("picture", None, None))).unwrap_err();
    assert!(reason(neither).contains("needs a file, a choose label, or both"));
    let long = "x".repeat(41);
    assert!(validate(&with_texture(chosen("picture", None, Some(&long)))).is_err());
    assert!(validate(&with_texture(chosen("picture", None, Some("  ")))).is_err());
    assert!(validate(&with_texture(chosen("picture", None, Some("Bad\tlabel")))).is_err());
    let forty = "x".repeat(40);
    validate(&with_texture(chosen("picture", None, Some(&forty)))).unwrap();
    assert!(validate(&with_texture(chosen("picture", Some("../default.png"), Some("Picture")))).is_err());
}

#[test]
fn a_chosen_texture_is_read_from_the_manifest_and_an_unknown_field_is_refused() {
    let shaders = json!([{"id": "own", "name": "Own", "kind": "background", "source": "own.wgsl",
        "textures": [{"name": "picture", "choose": "Picture", "file": "default.png"}]}]);
    let plugin = crate::parse_manifest(
        json!({"id": "own", "name": "Own", "version": "1", "capabilities": ["shaders@0.2"], "shaders": shaders}).to_string().as_bytes(),
        "own",
    )
    .unwrap();
    assert_eq!(plugin.shaders[0].textures[0].choose.as_deref(), Some("Picture"));
    assert_eq!(plugin.shaders[0].textures[0].file.as_deref(), Some("default.png"));
    let only_label = json!([{"id": "own", "name": "Own", "kind": "background", "source": "own.wgsl",
        "textures": [{"name": "picture", "choose": "Picture"}]}]);
    let plugin = crate::parse_manifest(
        json!({"id": "own", "name": "Own", "version": "1", "capabilities": ["shaders@0.2"], "shaders": only_label}).to_string().as_bytes(),
        "own",
    )
    .unwrap();
    assert!(plugin.shaders[0].textures[0].file.is_none());
    let serialized = serde_json::to_value(&plugin.shaders[0].textures[0]).unwrap();
    assert!(serialized.get("file").is_none(), "{serialized}");
    let unknown = json!([{"id": "own", "name": "Own", "kind": "background", "source": "own.wgsl",
        "textures": [{"name": "picture", "choose": "Picture", "tint": "red"}]}]);
    assert!(
        crate::parse_manifest(
            json!({"id": "own", "name": "Own", "version": "1", "capabilities": ["shaders@0.2"], "shaders": unknown}).to_string().as_bytes(),
            "own",
        )
        .is_err()
    );
}

#[test]
fn a_chosen_picture_needs_shaders_0_2_and_a_background() {
    let shaders = json!([{"id": "own", "name": "Own", "kind": "background", "source": "own.wgsl",
        "textures": [{"name": "picture", "choose": "Picture"}]}]);
    let old = manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.1"], "shaders": shaders})).unwrap_err();
    assert!(old.to_string().contains("shaders@0.2"), "{old}");
    manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.2"], "shaders": shaders})).unwrap();
    let mut tint = tint_shader();
    tint.textures = vec![chosen("picture", None, Some("Picture"))];
    assert!(reason(validate(&[tint]).unwrap_err()).contains("only a background"));
}

/// Without a grid the state names are the plugin's own, as before `state` existed: a `fn state` helper
/// and private `sc_` globals still compile.
#[test]
fn a_shader_without_a_grid_may_use_state_and_sc_names_of_its_own() {
    let source = format!(
        "var<private> sc_x: f32 = 1.0;\nvar<private> sc_state: f32 = 2.0;\nfn state(v: f32) -> f32 {{ return v * sc_x * sc_state; }}\n{GRADIENT}"
    );
    compile(&background(&[]), &source).unwrap();
}

#[test]
fn a_state_grid_needs_shaders_0_2_and_a_background() {
    let shaders = json!([{"id": "trails", "name": "Trails", "kind": "background", "source": "trails.wgsl", "animated": true,
        "state": {"width": 64, "height": 64}}]);
    let old = manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.1"], "shaders": shaders})).unwrap_err();
    assert!(old.to_string().contains("shaders@0.2"), "{old}");
    manifest(json!({"id": "sky", "name": "Sky", "version": "1", "capabilities": ["shaders@0.2"], "shaders": shaders})).unwrap();
    let tint = Shader { kind: ShaderKind::Tint, ..stateful(64, 64) };
    assert!(validate(&[tint]).is_err(), "only a background keeps a state grid");
}

fn screen_shader() -> Shader {
    Shader { id: "crt".into(), name: "CRT".into(), kind: ShaderKind::Screen, source: "crt.wgsl".into(), animated: true, ..background(&[]) }
}

/// A screen shader reads the frame through the host's sc_frame and sc_frame_texel, which spend no
/// budget, and binds the frame after the textures.
#[test]
fn a_screen_shader_samples_the_frame_and_binds_it_after_the_textures() {
    let source = "fn screen(px: ScScreen) -> vec4<f32> {
    let rows = px.frame_size.y;
    let band = 0.5 + 0.5 * cos(px.uv.y * rows * 6.2831853);
    var glow = vec3<f32>(0.0);
    for (var i = 0; i < 4; i = i + 1) {
        glow = glow + sc_frame(px.uv + vec2<f32>(f32(i) / sc.size.x, 0.0)).rgb;
    }
    let raw = sc_frame_texel(vec2<i32>(px.uv * px.frame_size));
    return vec4<f32>(mix(raw.rgb, glow * 0.25, sc.settings.x) * band, 1.0);
}
";
    let compiled = compile(&screen_shader(), source).unwrap();
    assert!(compiled.bindings.contains(&(SCREEN_FRAME_BINDING, Resource::Texture)));
    assert!(compiled.wgsl.contains("fn sc_fragment"));
    let reason = |source: &str| reason(compile(&screen_shader(), source).unwrap_err());
    assert!(reason("fn other() {}").contains("needs fn screen(px: ScScreen)"));
    assert!(
        reason("@group(0) @binding(9) var mine: texture_2d<f32>;\nfn screen(px: ScScreen) -> vec4<f32> { return vec4<f32>(1.0); }")
            .contains("declares the resource")
    );
    assert!(reason("fn sc_frame_at(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(0.0); }\nfn screen(px: ScScreen) -> vec4<f32> { return sc_frame_at(px.uv); }").contains("belong to the host"));
}

/// A shader drawn alone reads its time and settings and no frame.
#[test]
fn a_screen_shader_may_draw_without_a_frame() {
    let source = "fn screen(px: ScScreen) -> vec4<f32> {
    let t = sc.time;
    return vec4<f32>(0.5 + 0.5 * sin(px.position.x * 0.05 + t), 0.5 + 0.5 * sin(px.position.y * 0.05 - t), sc.settings.x, 1.0);
}
";
    assert!(compile(&screen_shader(), source).is_ok());
}

#[test]
fn overlay_manifest_requires_0_3() {
    let shaders = json!([{"id":"dot","name":"Dot","kind":"overlay","source":"dot.wgsl","sprites":2}]);
    for cap in ["shaders@0.1", "shaders@0.2"] {
        assert!(manifest(json!({"id":"sky","name":"Sky","version":"1","capabilities":[cap],"shaders":shaders})).is_err());
    }
    manifest(json!({"id":"sky","name":"Sky","version":"1","capabilities":["shaders@0.3"],"shaders":shaders})).unwrap();
}

#[test]
fn overlay_placement_and_frame_contract() {
    let shader = Shader { kind: ShaderKind::Overlay, sprites: Some(2), ..background(&[]) };
    let source = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(sc.pointer, 20.0, 20.0), 1u, i); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(sc.reduced_motion + f32(sc.clicks)); }";
    let compiled = compile(&shader, source).unwrap();
    assert!(compiled.wgsl.contains("sc_place_main"));
    assert!(compiled.bindings.contains(&(0, Resource::Uniform(FRAME_HOST_UNIFORM_BYTES as u64))));
    assert!(compile(&Shader { sprites: Some(5), ..shader }, source).is_err());
    let sprite = Sprite { rect: [0.0, 0.0, 256.0, 256.0], show: true, clicks: true };
    validate_sprites(&[sprite]).unwrap();
    assert!(validate_sprites(&[sprite; 2]).is_err());
    assert!(validate_sprites(&[Sprite { clicks: false, ..sprite }; 5]).is_err());
    assert!(validate_sprites(&[Sprite { rect: [0.0, 0.0, 257.0, 1.0], ..sprite }]).is_err());
    assert!(validate_sprites(&[Sprite { rect: [f32::NAN; 4], ..sprite }]).is_err());
    assert!(compile_with_frame(&tint_shader(), "fn tint(r: ScRegion) -> vec4<f32> { return vec4<f32>(sc.pointer,0.0,1.0); }").is_err());
    compile_with_frame(&tint_shader(), "fn tint(r: ScRegion) -> vec4<f32> { return vec4<f32>(sc.reduced_motion); }").unwrap();
}

#[test]
fn an_overlay_asks_for_the_idle_turn_by_manifest_and_defines_idle_turn() {
    let place = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(0.0, 0.0, 8.0, 8.0), 1u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(1.0); }";
    let asking = Shader { kind: ShaderKind::Overlay, sprites: Some(1), idle_turn: true, ..background(&[]) };
    // Asked for but not defined: refused with the signature it needs.
    let error = compile(&asking, place).unwrap_err().to_string();
    assert!(error.contains("fn idle_turn() -> f32"), "{error}");
    // Defined and asked for: the answer is written after the sprites.
    let defined = format!("{place} fn idle_turn() -> f32 {{ return 20.0; }}");
    let compiled = compile(&asking, &defined).unwrap();
    assert!(compiled.wgsl.contains("idle_turn()"));
    // Not asked for: the function, if the source has one, is never called, and the answer is 0.
    let quiet = Shader { idle_turn: false, ..asking.clone() };
    let compiled = compile(&quiet, &defined).unwrap();
    assert!(!compiled.wgsl.contains("sc_sprites[n] = ScSprite(vec4<f32>(idle_turn()"));
    compile(&quiet, place).unwrap();
    // Only overlays may ask.
    assert!(validate(&[Shader { idle_turn: true, ..background(&[]) }]).is_err());
    // The manifest key round-trips, and is left out when off.
    let shaders = json!([{"id":"cat","name":"Cat","kind":"overlay","source":"cat.wgsl","sprites":1,"idle_turn":true}]);
    let parsed = manifest(json!({"id":"sky","name":"Sky","version":"1","capabilities":["shaders@0.3"],"shaders":shaders})).unwrap();
    assert!(parsed.shaders.iter().all(|s| s.idle_turn));
    assert!(serde_json::to_value(&quiet).unwrap().get("idle_turn").is_none());
}

#[test]
fn frame_uniforms_are_additive_and_kind_limited() {
    for (shader, source) in [
        (background(&[]), GRADIENT),
        (tint_shader(), AMBER),
        (panel(&[]), FROST),
        (screen_shader(), "fn screen(px: ScScreen) -> vec4<f32> { return vec4<f32>(1.0); }"),
    ] {
        let source = source.replace("return ", "let motion = sc.reduced_motion; return ");
        let compiled = compile_with_frame(&shader, &source).unwrap();
        assert!(compiled.bindings.contains(&(0, Resource::Uniform(FRAME_HOST_UNIFORM_BYTES as u64))));
        let data = FrameValues { pointer: [10.0, 20.0], clicks: 3, reduced_motion: true, ..Default::default() }
            .uniforms(&[0; HOST_UNIFORM_BYTES], shader.kind)
            .unwrap();
        assert_eq!(data.len(), FRAME_HOST_UNIFORM_BYTES);
        assert_eq!(&data[..160], &[0; 160]);
        assert_eq!(&data[172..176], &1.0_f32.to_le_bytes());
    }
    assert!(compile(&background(&[]), GRADIENT).unwrap().bindings.contains(&(0, Resource::Uniform(160))));
}

#[test]
fn overlay_place_is_budgeted_and_can_read_state() {
    let shader = Shader { kind: ShaderKind::Overlay, sprites: Some(1), ..stateful(8, 1) };
    let source = "fn state(px: ScStatePixel) -> vec4<f32> { return vec4<f32>(sc.pointer, f32(sc.clicks), sc.reduced_motion); } fn place(i: u32) -> ScSprite { var x = 0.0; loop { x += 1.0; } return ScSprite(vec4<f32>(textureLoad(sc_state, vec2<i32>(0), 0).xy, x, 10.0), 1u, 1u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(px.uv,0.0,1.0); }";
    let compiled = compile(&shader, source).unwrap();
    assert!(compiled.wgsl.contains("fn sc_state_fragment"));
    let place = compiled.wgsl.split("fn place(").nth(1).unwrap().split("fn overlay(").next().unwrap();
    assert!(place.matches("sc_loop_budget").count() >= 4, "{place}");
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn overlay_prelude_requires_each_patch_once() {
    let shader = Shader { kind: ShaderKind::Overlay, sprites: Some(1), ..background(&[]) };
    overlay_prelude(&shader, PRELUDE, PlacePath::Compute).unwrap();
    for &(name, anchor, _) in OVERLAY_PATCHES {
        let broken = PRELUDE.replace(anchor, "");
        let error = overlay_prelude(&shader, &broken, PlacePath::Compute).unwrap_err().to_string();
        assert!(error.contains(name), "{name}: {error}");
        let duplicate = format!("{PRELUDE}\n{anchor}");
        assert!(overlay_prelude(&shader, &duplicate, PlacePath::Compute).is_err(), "{name}");
    }
}

#[test]
fn reduced_motion_background_and_tint_keep_versioned_layouts() {
    for (shader, source) in [
        (background(&[]), "fn background(px: ScPixel) -> vec4<f32> { return vec4<f32>(sc.reduced_motion); }"),
        (tint_shader(), "fn tint(r: ScRegion) -> vec4<f32> { return vec4<f32>(sc.reduced_motion); }"),
    ] {
        let compiled = compile_with_frame(&shader, source).unwrap();
        assert!(compiled.bindings.contains(&(0, Resource::Uniform(FRAME_HOST_UNIFORM_BYTES as u64))));
        naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
        for motion in [false, true] {
            let bytes = FrameValues { pointer: [-1.0; 2], clicks: 0, reduced_motion: motion, ..Default::default() }
                .uniforms(&[0; HOST_UNIFORM_BYTES], shader.kind)
                .unwrap();
            assert_eq!(&bytes[172..176], &f32::from(u8::from(motion)).to_le_bytes());
        }
        assert!(compile(&shader, source).is_err());
    }
    for (shader, source) in [(background(&[]), GRADIENT), (tint_shader(), AMBER)] {
        let legacy = compile(&shader, source).unwrap();
        assert!(legacy.bindings.contains(&(0, Resource::Uniform(160))));
        assert!(!legacy.wgsl.contains("reduced_motion"));
    }
}

#[test]
fn overlay_atlas_contract() {
    let value = json!({"id":"cat","name":"Cat","kind":"overlay","source":"cat.wgsl","sprites":1,"atlas":"cat.png"});
    let shader: Shader = serde_json::from_value(value).unwrap();
    assert_eq!(serde_json::to_value(&shader).unwrap()["atlas"], "cat.png");
    assert!(validate(std::slice::from_ref(&shader)).is_ok());
    let source = "fn place(i:u32)->ScSprite { return ScSprite(vec4<f32>(0.0,0.0,10.0,10.0),1u,0u); } fn overlay(px:ScSpritePixel)->vec4<f32> { return sc_atlas_sample(vec4<f32>(0.0,0.0,1.0,1.0),px.uv); }";
    assert!(compile(&shader, source).is_ok());
    for kind in ["background", "tint", "panel", "screen"] {
        let mut value = serde_json::to_value(&shader).unwrap();
        value["kind"] = json!(kind);
        value.as_object_mut().unwrap().remove("sprites");
        let other = serde_json::from_value(value).unwrap();
        assert!(validate(&[other]).is_err(), "{kind}");
    }
}

#[test]
fn overlay_atlas_pixels_and_limits() {
    use image::ImageEncoder;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(&[255, 0, 0, 128], 1, 1, image::ExtendedColorType::Rgba8).unwrap();
    assert_eq!(decode_atlas(&png).unwrap(), ([1, 1], vec![255, 0, 0, 128]));
    assert!(decode_atlas(b"not PNG").unwrap_err().contains("PNG"));
    assert!(decode_atlas(&vec![0; 4 * 1024 * 1024 + 1]).unwrap_err().contains("4 MiB"));
    let mut large = Vec::new();
    image::codecs::png::PngEncoder::new(&mut large).write_image(&vec![0; 2049 * 4], 2049, 1, image::ExtendedColorType::Rgba8).unwrap();
    assert_eq!(decode_atlas(&large).unwrap().0, [2049, 1], "the documented ceiling is 8192, not 2048");
    assert!(decode_atlas_within(&large, 2048).unwrap_err().contains("2048"));
    assert_eq!(decode_atlas_within(&large, 4096).unwrap().0, [2049, 1], "a device limit above the picture's side");
    assert_eq!(decode_atlas_within(&large, 1 << 20).unwrap().0, [2049, 1], "never more than the ceiling");
    let mut wide = Vec::new();
    image::codecs::png::PngEncoder::new(&mut wide).write_image(&vec![0; 8193 * 4], 8193, 1, image::ExtendedColorType::Rgba8).unwrap();
    assert!(decode_atlas_within(&wide, 1 << 20).unwrap_err().contains("8192"));
    for path in ["../cat.png", "/cat.png", "cat.jpg", "a/cat.png"] {
        let shader = serde_json::from_value(json!({"id":"cat","name":"Cat","kind":"overlay","source":"cat.wgsl","sprites":1,"atlas":path})).unwrap();
        assert!(validate(&[shader]).is_err(), "{path}");
    }
}

#[test]
fn shader_activity_and_edge_inputs() {
    let overlay = Shader { kind: ShaderKind::Overlay, sprites: Some(1), ..background(&[]) };
    let source = "fn place(i: u32) -> ScSprite { let e = sc_edge(0u); return ScSprite(e.rect, e.kind, sc.edge_count); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(f32(sc.activity)); }";
    let compiled = compile_with_frame(&overlay, source).unwrap();
    assert!(compiled.bindings.contains(&(0, Resource::Uniform(FRAME_HOST_UNIFORM_BYTES as u64))));
    assert!(compile(&overlay, source).is_ok());
    // Only an overlay is told where the host's UI is: not a background, and no `sc.occupied` at all.
    let background_source = "fn background(px: ScPixel) -> vec4<f32> { return vec4<f32>(f32(sc.edge_count)); }";
    assert!(compile_with_frame(&background(&[]), background_source).is_err());
    assert!(compile_with_frame(&background(&[]), "fn background(px: ScPixel) -> vec4<f32> { return sc_edge(0u).rect; }").is_err());
    assert!(compile_with_frame(&background(&[]), "fn background(px: ScPixel) -> vec4<f32> { return sc.occupied[0]; }").is_err());
    assert!(compile_with_frame(&overlay, "fn place(i: u32) -> ScSprite { return ScSprite(sc.occupied[0], 1u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(0.0); }").is_err());
    // The host's own function name cannot be taken by a plugin.
    assert!(compile_with_frame(&overlay, "fn sc_edge(i: u32) -> u32 { return i; } fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(0.0), 0u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(0.0); }").is_err());
}

#[test]
fn shader_activity_and_edge_uniform_offsets() {
    let mut edges = [[0.0; 4]; MAX_EDGES];
    let mut kinds = [0; MAX_EDGES];
    for (i, (edge, kind)) in edges.iter_mut().zip(kinds.iter_mut()).enumerate() {
        *edge = [i as f32 + 1.0, 2.0, 30.0, 40.0];
        *kind = (i % 4) as u32;
    }
    let frame = FrameValues { activity: 15, edges, edge_kinds: kinds, edge_count: 3, ..Default::default() };
    let bytes = frame.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
    assert_eq!(bytes.len(), FRAME_HOST_UNIFORM_BYTES);
    assert_eq!(&bytes[..160], &[0; 160], "the 0.2 layout is untouched");
    assert_eq!(&bytes[176..180], &15_u32.to_le_bytes());
    assert_eq!(&bytes[180..184], &3_u32.to_le_bytes());
    assert_eq!(&bytes[184..192], &[0; 8]);
    // Edge 0, then edge 2 (the last listed), then edge 3 (not listed: zero).
    assert_eq!(&bytes[192..196], &1.0_f32.to_le_bytes());
    assert_eq!(&bytes[204..208], &40.0_f32.to_le_bytes());
    assert_eq!(&bytes[192 + 32..192 + 36], &3.0_f32.to_le_bytes());
    assert!(bytes[192 + 48..448].iter().all(|b| *b == 0));
    // Kinds follow the rectangles, four to a row; unlisted kinds are zero.
    assert_eq!(&bytes[448..452], &0_u32.to_le_bytes());
    assert_eq!(&bytes[452..456], &1_u32.to_le_bytes());
    assert_eq!(&bytes[456..460], &2_u32.to_le_bytes());
    assert!(bytes[460..].iter().all(|b| *b == 0));
    // More than sixteen is clamped, and an unknown kind falls back to the gizmo.
    let many = FrameValues { edges, edge_kinds: [9; MAX_EDGES], edge_count: 99, ..Default::default() };
    let bytes = many.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
    assert_eq!(&bytes[180..184], &16_u32.to_le_bytes());
    assert_eq!(&bytes[448..452], &3_u32.to_le_bytes());
    // The Save target keeps its distinct kind for the cat reminder.
    let save = FrameValues { edges, edge_kinds: [4; MAX_EDGES], edge_count: 1, ..Default::default() };
    let bytes = save.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
    assert_eq!(&bytes[448..452], &4_u32.to_le_bytes());
    // A non-finite rectangle is passed as zero.
    let nan = FrameValues { edges: [[f32::NAN; 4]; MAX_EDGES], edge_count: 1, ..Default::default() };
    assert!(nan.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap()[192..208].iter().all(|b| *b == 0));
    // Backgrounds and every other kind get no edges, and tints no activity either.
    for kind in [ShaderKind::Background, ShaderKind::Tint, ShaderKind::Panel, ShaderKind::Screen] {
        let other = frame.uniforms(&[0; HOST_UNIFORM_BYTES], kind).unwrap();
        assert!(other[180..].iter().all(|b| *b == 0), "{kind:?}");
    }
    let tint = frame.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Tint).unwrap();
    assert!(tint[176..].iter().all(|b| *b == 0));
}

const PLACE_SAMPLE: &str = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(sc.pointer + vec2<f32>(f32(i), 1.0), 20.0, 20.0), 1u, i % 2u); }
fn overlay(px: ScSpritePixel) -> vec4<f32> { return sc_atlas_sample(vec4<f32>(0.0, 0.0, 1.0, 1.0), px.uv) + vec4<f32>(sc_edge(0u).rect.x * 0.0); }
";

fn overlay_shader() -> Shader {
    Shader { kind: ShaderKind::Overlay, sprites: Some(2), ..background(&[]) }
}

/// The compiled module written as the graphics layer writes it for WebGL2 (GLSL ES 3.00), for each
/// of `entries`: the stage and the name.
fn webgl(compiled: &Compiled, entries: &[(naga::ShaderStage, &str)]) -> Vec<String> {
    let module = naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap();
    let options = naga::back::glsl::Options { version: naga::back::glsl::Version::Embedded { version: 300, is_webgl: true }, ..Default::default() };
    entries
        .iter()
        .map(|&(shader_stage, name)| {
            let pipeline = naga::back::glsl::PipelineOptions { shader_stage, entry_point: name.into(), multiview: None };
            let mut out = String::new();
            naga::back::glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, Default::default())
                .and_then(|mut writer| writer.write())
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            out
        })
        .collect()
}

#[test]
fn overlay_prelude_per_place_path() {
    let shader = overlay_shader();
    let compute = compile_placed(&shader, PLACE_SAMPLE, PlacePath::Compute).unwrap();
    assert_eq!(compute, compile_with_frame(&shader, PLACE_SAMPLE).unwrap(), "compute is the default path");
    assert!(compute.wgsl.contains("sc_place_main") && compute.wgsl.contains("var<storage"));
    let render = compile_placed(&shader, PLACE_SAMPLE, PlacePath::Render).unwrap();
    for banned in ["storage", "@compute", "sc_place_main", "sc_sprites", "workgroup", "arrayLength"] {
        assert!(!render.wgsl.contains(banned), "the render path declares {banned}:\n{}", render.wgsl);
    }
    assert!(render.wgsl.contains("sc_place_vertex") && render.wgsl.contains("sc_place_fragment"));
    assert!(render.bindings.iter().all(|(_, resource)| *resource != Resource::Other), "{:?}", render.bindings);
}

#[test]
fn overlay_render_path_translates_to_webgl2() {
    use naga::ShaderStage::{Fragment, Vertex};
    let render = compile_placed(&overlay_shader(), PLACE_SAMPLE, PlacePath::Render).unwrap();
    let out = webgl(&render, &[(Vertex, "sc_vertex"), (Fragment, "sc_fragment"), (Vertex, "sc_place_vertex"), (Fragment, "sc_place_fragment")]);
    assert!(out.iter().all(|text| text.contains("#version 300 es") && !text.contains("buffer")), "{out:?}");
}

#[test]
fn overlay_compute_path_still_validates_for_desktop_graphics() {
    use naga::ShaderStage::Compute;
    let compute = compile_placed(&overlay_shader(), PLACE_SAMPLE, PlacePath::Compute).unwrap();
    let module = naga::front::wgsl::parse_str(&compute.wgsl).unwrap();
    assert!(module.entry_points.iter().any(|e| e.stage == Compute && e.name == "sc_place_main"));
}

#[test]
fn a_plugin_cannot_declare_the_other_paths_host_entry_points() {
    let shader = overlay_shader();
    let fragment = format!("{PLACE_SAMPLE}@fragment fn sc_place_fragment() -> @location(0) vec4<u32> {{ return vec4<u32>(0u); }}\n");
    assert!(compile_placed(&shader, &fragment, PlacePath::Compute).is_err());
    let storage = format!("{PLACE_SAMPLE}@group(1) @binding(0) var<storage, read_write> sc_sprites: array<ScSprite>;\n");
    assert!(compile_placed(&shader, &storage, PlacePath::Render).is_err(), "no storage buffer slips in through a host name");
}

#[test]
fn placement_texels_round_trip() {
    for sprite in [
        Sprite { rect: [1.5, -2.25, 64.0, 0.0], show: true, clicks: false },
        Sprite { rect: [f32::MAX, f32::MIN_POSITIVE, 256.0, 255.5], show: false, clicks: true },
        Sprite { rect: [0.0; 4], show: false, clicks: false },
    ] {
        assert_eq!(unpack_sprite(pack_sprite(&sprite)), sprite);
    }
    let texels = pack_sprite(&Sprite { rect: [1.0, 2.0, 3.0, 4.0], show: true, clicks: true });
    assert_eq!(texels[0], [1.0_f32.to_bits(), 2.0_f32.to_bits(), 3.0_f32.to_bits(), 4.0_f32.to_bits()]);
    assert_eq!(texels[1], [1, 1, 0, 0]);
    assert!(unpack_sprite([[0; 4], [7, 0, 9, 9]]).show, "nonzero flags are true");
}

const DEPTH_OVERLAY: &str = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(0.0, 0.0, 10.0, 10.0), 1u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { let d = textureLoad(sc_depth, vec2<i32>(0), 0).r; return vec4<f32>(d, 0.0, 0.0, 1.0); }";

#[test]
fn the_prelude_declares_sc_depth_only_for_an_overlay_that_asks() {
    let asking = Shader { kind: ShaderKind::Overlay, sprites: Some(1), depth: true, ..background(&[]) };
    let compiled = compile(&asking, DEPTH_OVERLAY).unwrap();
    assert!(compiled.wgsl.contains("sc_depth"), "{}", compiled.wgsl);
    assert!(compiled.bindings.iter().any(|(binding, resource)| *binding == DEPTH_BINDING && *resource == Resource::Texture));
    naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();

    let silent = Shader { depth: false, ..asking.clone() };
    let error = reason(compile(&silent, DEPTH_OVERLAY).unwrap_err());
    assert!(error.contains("\"depth\": true"), "{error}");
    let plain = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(0.0, 0.0, 10.0, 10.0), 1u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(1.0); }";
    assert!(!compile(&silent, plain).unwrap().wgsl.contains("sc_depth"));
    assert!(!compile(&silent, plain).unwrap().bindings.iter().any(|(binding, _)| *binding == DEPTH_BINDING));
    // The host's name cannot be declared by the plugin.
    let own = format!("@group(0) @binding(11) var sc_depth: texture_2d<f32>;\n{plain}");
    assert!(compile(&silent, &own).is_err());
}

#[test]
fn only_an_overlay_may_ask_for_depth() {
    let overlay: Shader =
        serde_json::from_value(json!({"id":"cat","name":"Cat","kind":"overlay","source":"cat.wgsl","sprites":1,"depth":true})).unwrap();
    assert!(overlay.depth);
    assert_eq!(serde_json::to_value(&overlay).unwrap()["depth"], true);
    validate(std::slice::from_ref(&overlay)).unwrap();
    let off: Shader = serde_json::from_value(json!({"id":"cat","name":"Cat","kind":"overlay","source":"cat.wgsl","sprites":1})).unwrap();
    assert!(!off.depth && serde_json::to_value(&off).unwrap().get("depth").is_none());
    let other = Shader { depth: true, ..background(&[]) };
    assert!(validate(&[other]).is_err());
}

#[test]
fn the_depth_picture_has_one_texel_per_four_points() {
    assert_eq!(depth_size([1920.0, 1080.0], 16384), [480, 270]);
    assert_eq!(depth_size([1921.0, 1079.5], 16384), [481, 270]);
    assert_eq!(depth_size([0.0, f32::NAN], 16384), [1, 1]);
    assert_eq!(depth_size([1.0, 4.0], 16384), [1, 1]);
    assert_eq!(depth_size([100000.0, 8.0], 2048), [2048, 2]);
}

#[test]
fn depth_bytes_run_from_one_at_the_nearest_to_255_at_the_farthest_and_zero_for_no_model() {
    let bytes = depth_bytes(&[None, Some(2.0), Some(3.0), Some(4.0), None]);
    assert_eq!(bytes, [0, 1, 128, 255, 0]);
    assert!(bytes.iter().all(|b| *b == 0 || *b >= 1), "a model texel is never 0");
    assert_eq!(depth_bytes(&[Some(0.5), Some(0.5)]), [1, 1], "one depth is the nearest");
    assert_eq!(depth_bytes(&[None, None]), [0, 0]);
    assert_eq!(depth_bytes(&[Some(f32::NAN), Some(1.0), Some(2.0)]), [0, 1, 255], "a bad value is no model");
}

#[test]
fn depth_bytes_have_no_scale() {
    let part = [None, Some(0.2), Some(0.35), Some(0.9), Some(0.2), None, Some(0.6)];
    let big: Vec<Option<f32>> = part.iter().map(|d| d.map(|d| d * 1000.0)).collect();
    assert_eq!(depth_bytes(&part), depth_bytes(&big), "the same relative depths at 1x and 1000x");
    let shifted: Vec<Option<f32>> = part.iter().map(|d| d.map(|d| d + 40.0)).collect();
    assert_eq!(depth_bytes(&part), depth_bytes(&shifted));
}

#[test]
fn a_frame_with_no_model_is_all_zero() {
    assert_eq!(depth_bytes(&vec![None; 64]), vec![0; 64]);
    assert_eq!(depth_bytes(&[]), Vec::<u8>::new());
}

/// A manifest with the values `treats` and `bowl`, and the given value entries.
fn values_manifest(entries: serde_json::Value) -> crate::Result<crate::Manifest> {
    manifest(json!({"id":"sky","name":"Sky","version":"1","capabilities":["shaders@0.3"],
        "values":[{"id":"treats"},{"id":"bowl"}],"entries":entries}))
}

fn value_entry(extra: serde_json::Value) -> serde_json::Value {
    let mut entry = json!({"name":"treat","kind":"value","label":"Give a treat","value":"treats","op":"add","by":1,
        "input_schema":{"type":"object","x-solidcraft-icon":"icons/treat.svg"}});
    for (key, value) in extra.as_object().unwrap() {
        if value.is_null() {
            entry.as_object_mut().unwrap().remove(key);
        } else {
            entry[key] = value.clone();
        }
    }
    entry
}

#[test]
fn shader_values_manifest_declares_up_to_sixteen_values_and_entries_that_set_them() {
    let fill = json!({"name":"fill","kind":"value","label":"Fill the food bowl","value":"bowl","op":"time"});
    let reset = json!({"name":"reset","kind":"value","value":"treats","op":"set","by":0});
    let parsed = values_manifest(json!([value_entry(json!({})), fill, reset])).unwrap();
    assert_eq!(parsed.values.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["treats", "bowl"]);
    assert_eq!((parsed.value_index("bowl"), parsed.value_index("nope")), (Some(1), None));
    let listed = parsed.value_entry("treat").unwrap().to_entry();
    assert_eq!((listed.kind, listed.effect, listed.label.as_str()), (crate::EntryKind::Command, crate::Effect::Read, "Give a treat"));
    assert_eq!(listed.input_schema["x-solidcraft-icon"], "icons/treat.svg", "the icon is read from the schema like any entry's");
    // The manifest round-trips, so the app can list it.
    let text = serde_json::to_vec(&parsed).unwrap();
    assert_eq!(crate::parse_manifest(&text, "sky").unwrap().entries, parsed.entries);
    // Sixteen values are the most.
    let many = |n: usize| (0..n).map(|i| json!({"id": format!("v{i}")})).collect::<Vec<_>>();
    let with =
        |values: Vec<serde_json::Value>| manifest(json!({"id":"sky","name":"Sky","version":"1","capabilities":["shaders@0.3"],"values":values}));
    with(many(16)).unwrap();
    assert!(with(many(17)).is_err(), "a manifest declaring 17 values is refused");
    // Names: lowercase letters, digits, and dashes, distinct.
    for bad in [
        json!([{"id":"Treats"}]),
        json!([{"id":"a_b"}]),
        json!([{"id":""}]),
        json!([{"id":"-a"}]),
        json!([{"id":"a"},{"id":"a"}]),
        json!([{"id":"a","x":1}]),
    ] {
        assert!(manifest(json!({"id":"sky","name":"Sky","version":"1","capabilities":["shaders@0.3"],"values":bad})).is_err(), "{bad}");
    }
}

#[test]
fn shader_values_manifest_refuses_bad_value_entries() {
    let refused = |entries: serde_json::Value| values_manifest(entries).unwrap_err().to_string();
    // A value entry naming a value the plugin does not declare.
    let undeclared = refused(json!([value_entry(json!({"value":"hunger"}))]));
    assert!(undeclared.contains("entries.treat.value") && undeclared.contains("hunger"), "{undeclared}");
    // `by` is needed by set and add, refused for time, and within a million.
    assert!(refused(json!([value_entry(json!({"by":null}))])).contains("by"));
    assert!(refused(json!([value_entry(json!({"op":"time"}))])).contains("by"));
    assert!(refused(json!([value_entry(json!({"by":2_000_000}))])).contains("by"));
    values_manifest(json!([value_entry(json!({"by":-1_000_000}))])).unwrap();
    // Names: valid, distinct, and the other fields known.
    for entry in [
        value_entry(json!({"name":"Treat"})),
        value_entry(json!({"name":"a_b"})),
        value_entry(json!({"kind":"command"})),
        value_entry(json!({"op":"multiply"})),
        value_entry(json!({"label":"\u{7}"})),
        value_entry(json!({"colour":"red"})),
    ] {
        assert!(values_manifest(json!([entry])).is_err(), "{entry}");
    }
    assert!(values_manifest(json!([value_entry(json!({})), value_entry(json!({"value":"bowl"}))])).is_err(), "a name is used once");
    // A value entry takes no inputs.
    assert!(values_manifest(json!([value_entry(json!({"input_schema":{"type":"object","properties":{"n":{"type":"number"}}}}))])).is_err());
    assert!(values_manifest(json!([value_entry(json!({"input_schema":{"type":"object","required":["n"]}}))])).is_err());
    assert!(values_manifest(json!([value_entry(json!({"input_schema":{"type":"array"}}))])).is_err());
    // Needs `shaders@0.3`, and no more than 32 entries.
    for cap in ["shaders@0.1", "shaders@0.2"] {
        let old = manifest(json!({"id":"sky","name":"Sky","version":"1","capabilities":[cap],"values":[{"id":"treats"}]}));
        assert!(old.unwrap_err().to_string().contains("shaders@0.3"));
    }
    let many: Vec<_> = (0..33).map(|i| value_entry(json!({"name": format!("e{i}")}))).collect();
    assert!(values_manifest(json!(many)).is_err());
}

#[test]
fn shader_values_prelude_declares_sc_value_for_overlays_only() {
    let overlay = Shader { kind: ShaderKind::Overlay, sprites: Some(1), ..background(&[]) };
    let source = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(sc_value(0u), sc_value(15u), sc_value(99u), 1.0), 1u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(sc_value(1u)); }";
    let compiled = compile_with_frame(&overlay, source).unwrap();
    assert!(compiled.wgsl.contains("fn sc_value(i: u32) -> f32"));
    assert!(compile(&overlay, source).is_ok());
    // The host's own function: a plugin cannot declare one with its name, and costs no loop budget.
    let own = "fn sc_value(i: u32) -> f32 { return 1.0; } fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(0.0), 0u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(0.0); }";
    assert!(compile_with_frame(&overlay, own).is_err());
    // No other kind has it, with, or without the frame values.
    for (shader, source) in [
        (background(&[]), "fn background(px: ScPixel) -> vec4<f32> { return vec4<f32>(sc_value(0u)); }"),
        (tint_shader(), "fn tint(r: ScRegion) -> vec4<f32> { return vec4<f32>(sc_value(0u)); }"),
        (panel(&[]), "fn panel(px: ScPanel) -> vec4<f32> { return vec4<f32>(sc_value(0u)); }"),
        (screen_shader(), "fn screen(px: ScScreen) -> vec4<f32> { return vec4<f32>(sc_value(0u)); }"),
    ] {
        assert!(compile_with_frame(&shader, source).is_err(), "{:?}", shader.kind);
        assert!(compile(&shader, source).is_err(), "{:?}", shader.kind);
        assert!(!compile_with_frame(&shader, &source.replace("sc_value(0u)", "0.0")).unwrap().wgsl.contains("fn sc_value"));
    }
    assert!(compile_with_frame(&background(&[]), "fn background(px: ScPixel) -> vec4<f32> { return vec4<f32>(sc.sc_values[0]); }").is_err());
}

#[test]
fn shader_values_uniform_offsets_keep_the_earlier_layouts() {
    assert_eq!(FRAME_HOST_UNIFORM_BYTES, 592, "the sixteen values follow the edges, after the 0.2 layout and the 0.3 frame inputs");
    let overlay = Shader { kind: ShaderKind::Overlay, sprites: Some(1), ..background(&[]) };
    let source = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(sc_value(0u)), 1u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(0.0); }";
    let compiled = compile_with_frame(&overlay, source).unwrap();
    let module = naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    let (_, host) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ScHost")).unwrap();
    let naga::TypeInner::Struct { members, span } = &host.inner else { panic!("ScHost is a struct") };
    let at = |name: &str| members.iter().find(|m| m.name.as_deref() == Some(name)).map(|m| m.offset);
    assert_eq!(
        (at("settings"), at("pointer"), at("sc_edges"), at("sc_edge_kinds"), at("sc_values")),
        (Some(144), Some(160), Some(192), Some(448), Some(512))
    );
    assert_eq!(*span as usize, FRAME_HOST_UNIFORM_BYTES);
    // The bytes: the first 160 are the caller's, and the values are at 512, in order.
    let values = [1.0, -2.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0];
    let frame = FrameValues { values, ..Default::default() };
    let bytes = frame.uniforms(&[7; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
    assert_eq!(bytes.len(), 592);
    assert_eq!(&bytes[..160], &[7; 160]);
    assert!(bytes[160..512].iter().all(|b| *b == 0), "the pointer, clicks, edges, and kinds are where they were");
    for (i, value) in values.iter().enumerate() {
        assert_eq!(&bytes[512 + i * 4..516 + i * 4], &value.to_le_bytes(), "value {i}");
    }
    // Only finite numbers within a million are passed on.
    let hostile = FrameValues {
        values: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 2.0e9, -2.0e9, 0.5, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.5],
        ..Default::default()
    };
    let bytes = hostile.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
    let read = |i: usize| f32::from_le_bytes(bytes[512 + i * 4..516 + i * 4].try_into().unwrap());
    assert_eq!([read(0), read(1), read(2), read(3), read(4), read(5), read(7), read(15)], [0.0, 0.0, 0.0, 1.0e6, -1.0e6, 0.5, 1.0, 2.5]);
    // Another kind is told none of them.
    for kind in [ShaderKind::Background, ShaderKind::Tint, ShaderKind::Panel, ShaderKind::Screen] {
        assert!(frame.uniforms(&[0; HOST_UNIFORM_BYTES], kind).unwrap()[512..].iter().all(|b| *b == 0), "{kind:?}");
    }
}

#[test]
fn shader_values_store_sets_adds_stamps_and_clamps() {
    use super::values::ValueStore;
    let store = ValueStore::default();
    assert_eq!(store.get("cat"), [0.0; MAX_VALUES], "all start at 0");
    assert_eq!(store.set("cat", 0, 2.5).unwrap(), 2.5);
    assert_eq!(store.add("cat", 0, 1.0).unwrap(), 3.5);
    assert_eq!(store.add("cat", 0, -0.5).unwrap(), 3.0);
    store.set_clock(12.5);
    assert_eq!(store.stamp("cat", 1).unwrap(), 12.5, "time puts the app's clock in the value");
    store.set_clock(20.0);
    assert_eq!(store.get("cat")[1], 12.5, "and keeps it");
    // Clamped to plus or minus a million, by set, and by add.
    assert_eq!(store.set("cat", 2, 1.0e9).unwrap(), 1.0e6);
    assert_eq!(store.set("cat", 2, -1.0e9).unwrap(), -1.0e6);
    store.set("cat", 3, 999_999.0).unwrap();
    assert_eq!(store.add("cat", 3, 5.0).unwrap(), 1.0e6);
    assert_eq!(store.add("cat", 3, f64::MAX / 2.0).unwrap(), 1.0e6);
    // A number that is not finite is refused and changes nothing.
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(store.set("cat", 0, bad).is_err());
        assert!(store.add("cat", 0, bad).is_err());
    }
    store.set_clock(f32::NAN);
    assert_eq!(store.stamp("cat", 4).unwrap(), 0.0, "a clock that is not a number reads 0");
    assert_eq!(store.get("cat")[0], 3.0);
    // Sixteen values, no more.
    assert!(store.set("cat", MAX_VALUES, 1.0).is_err());
    // Another plugin reads 0; a copy of the store is the same store; clearing takes them back.
    assert_eq!(store.get("dog"), [0.0; MAX_VALUES]);
    let copy = store.clone();
    copy.set("dog", 0, 9.0).unwrap();
    assert_eq!(store.get("dog")[0], 9.0);
    assert_eq!(store.get("cat")[0], 3.0);
    store.clear("cat");
    assert_eq!(store.get("cat"), [0.0; MAX_VALUES]);
    assert!(!store.any("cat") && store.any("dog"));
    // A new session's store has nothing in it.
    assert_eq!(ValueStore::default().get("dog"), [0.0; MAX_VALUES]);
}

#[test]
fn unsaved_inputs_are_overlay_only_and_use_the_frame_padding() {
    let overlay = Shader { kind: ShaderKind::Overlay, sprites: Some(1), ..background(&[]) };
    let source = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(sc.unsaved_minutes), 1u, sc.unsaved); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(1.0); }";
    let compiled = compile_with_frame(&overlay, source).unwrap();
    let module = naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    let (_, host) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ScHost")).unwrap();
    let naga::TypeInner::Struct { members, span } = &host.inner else { panic!("ScHost is a struct") };
    for (name, offset) in [("unsaved", 184), ("unsaved_minutes", 188)] {
        assert_eq!(members.iter().find(|m| m.name.as_deref() == Some(name)).unwrap().offset, offset);
    }
    assert_eq!(*span as usize, FRAME_HOST_UNIFORM_BYTES);
    for expression in ["f32(sc.unsaved)", "sc.unsaved_minutes"] {
        let source = format!("fn background(px: ScPixel) -> vec4<f32> {{ return vec4<f32>({expression}); }}");
        assert!(compile_with_frame(&background(&[]), &source).is_err());
    }
    let frame = FrameValues { unsaved: 1, unsaved_minutes: 2.5, ..Default::default() };
    let bytes = frame.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
    assert_eq!(&bytes[184..188], &1_u32.to_le_bytes());
    assert_eq!(&bytes[188..192], &2.5_f32.to_le_bytes());
    for kind in [ShaderKind::Background, ShaderKind::Tint, ShaderKind::Panel, ShaderKind::Screen] {
        let bytes = frame.uniforms(&[0; HOST_UNIFORM_BYTES], kind).unwrap();
        assert_eq!(&bytes[184..192], &[0; 8]);
    }
    for minutes in [f32::NAN, f32::INFINITY, -1.0] {
        let bytes = FrameValues { unsaved_minutes: minutes, ..frame }.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
        assert_eq!(&bytes[188..192], &0_f32.to_le_bytes());
    }
    let bytes = FrameValues { unsaved: 0, ..frame }.uniforms(&[0; HOST_UNIFORM_BYTES], ShaderKind::Overlay).unwrap();
    assert_eq!(&bytes[184..192], &[0; 8]);
}

#[test]
fn coat_palette_and_mask_are_opt_in() {
    let plain = compile(&overlay_shader(), PLACE_SAMPLE).unwrap();
    assert!(!plain.wgsl.contains("sc_coat_palette"));
    assert!(!plain.wgsl.contains("sc_mask:"));
    let shader = Shader { palette: true, mask: Some("mask.png".into()), atlas: Some("atlas.png".into()), ..overlay_shader() };
    let source = PLACE_SAMPLE.replace(
        "return sc_atlas_sample",
        "let mask = sc_mask_load(vec4<f32>(0.0, 0.0, 1.0, 1.0), px.uv); let colour = sc_palette(mask.x); return sc_atlas_sample",
    );
    let compiled = compile_placed(&shader, &source, PlacePath::Render).unwrap();
    assert!(compiled.wgsl.contains("@binding(12)"));
    assert!(compiled.wgsl.contains("@binding(13)"));
    webgl(&compiled, &[(naga::ShaderStage::Vertex, "sc_vertex"), (naga::ShaderStage::Fragment, "sc_fragment")]);
    assert!(validate(&[Shader { atlas: None, ..shader }]).unwrap_err().to_string().contains("mask"));
}

#[test]
fn synthetic_mask_matches_atlas() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 128, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let (size, bytes) = decode_mask(png.get_ref(), [2, 1], 8192).unwrap();
    assert_eq!(size, [2, 1]);
    assert_eq!(&bytes[..4], &[1, 2, 128, 255]);
    assert!(decode_mask(png.get_ref(), [1, 1], 8192).unwrap_err().contains("mask"));
}

#[test]
fn buttons_append_without_moving_existing_uniforms() {
    let overlay = Shader { kind: ShaderKind::Overlay, sprites: Some(1), ..background(&[]) };
    let source = "fn place(i: u32) -> ScSprite { return ScSprite(vec4<f32>(0.0), sc.buttons & 1u, 0u); } fn overlay(px: ScSpritePixel) -> vec4<f32> { return vec4<f32>(0.0); }";
    let compiled = compile_with_frame(&overlay, source).unwrap();
    let module = naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    let (_, host) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ScHost")).unwrap();
    let naga::TypeInner::Struct { members, .. } = &host.inner else { panic!("struct") };
    assert_eq!(members.iter().find(|m| m.name.as_deref() == Some("buttons")).unwrap().offset, 576);
    for kind in [ShaderKind::Overlay, ShaderKind::Background] {
        let bytes = FrameValues { buttons: 3, ..Default::default() }.uniforms(&[0; HOST_UNIFORM_BYTES], kind).unwrap();
        assert_eq!(&bytes[576..580], &(u32::from(kind == ShaderKind::Overlay)).to_le_bytes());
    }
}
