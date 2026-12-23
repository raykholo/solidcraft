//! Computes the tables of the studio that lights the viewport (`src/environment/tables.rs`) and
//! writes their texels for `src/environment.rs` to include, so no start of the app computes them.
// Display only, as in the crate itself: the platform's libm is fine here.
#![allow(clippy::disallowed_methods)]

#[path = "src/environment/tables.rs"]
mod tables;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=src/environment/tables.rs");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR")?);
    let (levels, irradiance) = tables::prefilter(tables::studio());
    let specular: Vec<u8> = levels.iter().flat_map(|level| tables::half_bytes(&level.rgb)).collect();
    std::fs::write(out.join("studio_specular.bin"), specular)?;
    std::fs::write(out.join("studio_irradiance.bin"), tables::half_bytes(&irradiance.rgb))?;
    std::fs::write(out.join("studio_dfg.bin"), tables::half_bytes(&tables::dfg()))?;
    Ok(())
}
