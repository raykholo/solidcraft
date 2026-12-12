// Mask bytes: part, region, local u, local v. See docs/coat-mask.md.
fn coat(c: vec4<f32>, cell_rect: vec4<f32>, uv: vec2<f32>) -> vec4<f32> {
    if sc_palette(14u).y == 1.0 { return c; }
    let raw = sc_mask_load(cell_rect, uv);
    let m = vec4<u32>(raw.x, raw.y & 3u, raw.zw);
    if m.x == 0u || m.x > 8u { return c; }
    var index = m.x - 1u;
    var base = vec3<f32>(0.9529412,0.627451,0.3215686);
    if m.x == 2u { base = vec3<f32>(0.7607843,0.372549,0.1333333); }
    if m.x == 3u || m.x == 4u { base = vec3<f32>(1.0,0.9647059,0.9176471); }
    if m.x == 6u { base = vec3<f32>(0.5607843,0.8156863,0.4156863); }
    if m.x == 8u { base = vec3<f32>(0.9490196,0.6392157,0.6392157); }
    var paint = sc_palette(index);
    if m.x == 5u { base = vec3<f32>(0.9529412,0.627451,0.3215686); }
    if paint.a == 0.0 { paint = sc_palette(0u); }
    let local = vec2<f32>(m.zw) / 255.0;
    if m.y == 3u && local.x > 0.85 && sc_palette(6u).a > 0.0 { paint = sc_palette(6u); }
    if m.x <= 5u || m.x == 7u {
        for (var i = 0u; i < 3u; i++) {
            let ink = sc_palette(8u+i); let g = sc_palette(11u+i);
            if ink.a > 0.0 && u32(g.w)%4u == m.y {
                var distance = length(local-g.xy);
                if g.w >= 4.0 { distance = abs(local.x-g.x); }
                let weight = 1.0-smoothstep(g.z*0.4,g.z*0.5,distance);
                paint = vec4<f32>(mix(paint.rgb,ink.rgb,weight),1.0);
            }
        }
    }
    let weights = vec3<f32>(0.2126,0.7152,0.0722);
    let shade = dot(c.rgb,weights)/max(dot(base,weights),0.001);
    // A bounded highlight range keeps both black and white fur modelled.
    let rgb = clamp((paint.rgb*0.88+vec3<f32>(0.025))*shade,vec3<f32>(0.008),vec3<f32>(0.98));
    if sc_palette(1u).a == 0.0 && (m.x <= 5u || m.x == 7u) {
        return vec4<f32>(paint.rgb * (f32(raw.y >> 2u)/63.0), c.a);
    }
    return vec4<f32>(rgb,c.a);
}
fn coat_sample(cell_rect: vec4<f32>, uv: vec2<f32>) -> vec4<f32> {
    return coat(sc_atlas_sample(cell_rect,uv),cell_rect,uv);
}
