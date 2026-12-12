fn place(i: u32) -> ScSprite {
    let x = free_spot(false); let s = cat_size();
    return ScSprite(vec4<f32>(x-s.x*.5,cat_y(),s),u32(x >= 0.),u32(x >= 0.));
}
fn overlay(px: ScSpritePixel) -> vec4<f32> {
    return coat_sample(cell(u32(NAP.x+2.)),px.uv);
}
