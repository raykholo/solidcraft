fn place(i: u32) -> ScSprite {
    let x = free_spot(false); let s = cat_size();
    return ScSprite(vec4<f32>(x-s.x*0.5,cat_y(),s),u32(x >= 0.0),u32(x >= 0.0));
}
fn overlay(px: ScSpritePixel) -> vec4<f32> {
    return sc_atlas_sample(cell(u32(NAP.x+2.0)),px.uv);
}
