// Boxes use points; the pointer uses physical view pixels.
fn place(i: u32) -> ScSprite {
    var centre = vec2<f32>(32.0, 32.0);
    if sc.reduced_motion == 0.0 && all(sc.pointer >= vec2<f32>(0.0)) {
        centre = sc.pointer / sc.scale;
    }
    return ScSprite(vec4<f32>(centre - vec2<f32>(12.0), 24.0, 24.0), 1u, 1u);
}

fn overlay(px: ScSpritePixel) -> vec4<f32> {
    let radius = length(px.uv - vec2<f32>(0.5));
    let alpha = 1.0 - smoothstep(0.42, 0.5, radius);
    let colour = select(sc.accent.rgb, sc.text.rgb, sc.clicks % 2u == 1u);
    return vec4<f32>(colour * alpha, alpha);
}
