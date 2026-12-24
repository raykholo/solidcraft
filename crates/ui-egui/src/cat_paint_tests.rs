use super::*;
use crate::cat_coat::Coat;
use crate::cat_pictures::{ATLAS, MASK, sheet};

fn painted(cell: usize, coat: &Coat, chonk: f32) -> Painted {
    let look = Look::new(coat.palette_with_chonk(chonk), sheet(ATLAS).unwrap(), sheet(MASK)).unwrap();
    let mut painting = Painting::new(cell);
    while !painting.advance(&look, 1_000_000) {}
    painting.finish()
}

fn filled(painted: &Painted) -> usize {
    painted.image.pixels.iter().filter(|color| color.a() > 128).count()
}

#[test]
fn the_tables_are_read_from_the_shader() {
    assert!(tables().iter().all(|table| table.len() == 211));
    assert_eq!(tables()[0][0].to_le_bytes(), [90, 76, 210, 124]);
    assert_eq!(tables()[1][0], 515_921_620);
}

/// The cat as it was drawn is the drawing, pixel for pixel, and needs no mask.
#[test]
fn the_default_cat_is_the_drawing_itself() {
    let coat = Coat::default();
    let atlas = sheet(ATLAS).unwrap();
    let look = Look::new(coat.palette_with_chonk(0.3), atlas.clone(), None).unwrap();
    assert!(Look::new(Coat::selected("tuxedo", "").unwrap().palette(), atlas.clone(), None).is_none(), "another coat waits for the mask");
    let mut painting = Painting::new(44);
    while !painting.advance(&look, 1000) {}
    let done = painting.finish();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let [r, g, b, a] = atlas.texel(44, x, y);
            assert_eq!(done.image.pixels[y * WIDTH + x], Color32::from_rgba_unmultiplied(r, g, b, a));
        }
    }
    assert!(done.cat.width() < 0.8 && done.cat.height() < 0.8, "the cat fills a part of its cell: {:?}", done.cat);
}

#[test]
fn coats_and_chonk_change_the_picture_and_every_breed_is_whole() {
    let default = Coat::default();
    let drawn = painted(44, &default, 0.3);
    let round = painted(44, &default, 1.0);
    let lean = painted(44, &default, 0.0);
    assert!(filled(&round) > filled(&drawn) && filled(&lean) < filled(&drawn));
    for id in ["tabby", "tuxedo", "calico", "persian", "scottish-fold"] {
        let coat = Coat::selected(id, "").unwrap();
        for cell in [0, 44, 56, 86] {
            for chonk in [0.0, 0.3, 1.0] {
                let cat = painted(cell, &coat, chonk);
                let part = filled(&cat) as f32 / filled(&painted(cell, &default, chonk)) as f32;
                assert!((0.8..1.8).contains(&part), "{id}, cell {cell}, chonk {chonk}: {part} of the house cat");
            }
        }
    }
    assert_ne!(painted(44, &Coat::selected("tuxedo", "").unwrap(), 0.3).image.pixels, drawn.image.pixels);
}

#[test]
fn a_cell_is_painted_in_small_steps() {
    let coat = Coat::selected("persian", "").unwrap();
    let look = Look::new(coat.palette_with_chonk(1.0), sheet(ATLAS).unwrap(), sheet(MASK)).unwrap();
    let mut painting = Painting::new(0);
    let mut steps = 0;
    while !painting.advance(&look, 24_000) {
        // One pixel may finish what it began.
        assert!(painting.spent < 24_000 + 3_000, "{}", painting.spent);
        steps += 1;
    }
    assert!((3..200).contains(&steps), "{steps} steps");
}

#[test]
fn the_screen_value_table_is_the_shaders_curve() {
    for value in 0..=255_u8 {
        let back = encode(linear()[usize::from(value)]) * 255.0;
        assert!((back - f32::from(value)).abs() < 0.3, "{value} came back as {back}");
    }
    assert_eq!(encode(0.0), 0.0);
    assert!((encode(1.0) - 1.0).abs() < 1e-5 && (encode(2.0) - 1.0).abs() < 1e-5);
}
