// Boxes use points; the pointer uses physical view pixels.
fn place(i: u32) -> ScSprite {
    var centre = vec2<f32>(32.0, 32.0);
    let following = sc.reduced_motion == 0.0 && all(sc.pointer >= vec2<f32>(0.0));
    if following {
        centre = sc.pointer / sc.scale;
    }
    // A click target under the pointer would take every click meant for the model:
    // the dot takes clicks only while it rests at its fixed spot.
    return ScSprite(vec4<f32>(centre - vec2<f32>(12.0), 24.0, 24.0), 1u, select(1u, 0u, following || (sc.activity & 8u) != 0u));
}

fn overlay(px: ScSpritePixel) -> vec4<f32> {
    let radius = length(px.uv - vec2<f32>(0.5));
    let alpha = 1.0 - smoothstep(0.42, 0.5, radius);
    let colour = select(sc.accent.rgb, sc.text.rgb, sc.clicks % 2u == 1u);
    return vec4<f32>(colour * alpha, alpha);
}
