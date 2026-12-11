//! SolidCat coat v1, shared by the window, CLI and palette host.
use serde_json::{Map, Value};

#[derive(Clone, Debug)]
pub struct Coat {
    pub name: String,
    palette: [[f32; 4]; 16],
}

pub const EXAMPLES: [&str; 4] = [
    include_str!("../../../assets/solidcat/coats/default.json"),
    include_str!("../../../assets/solidcat/coats/tabby.json"),
    include_str!("../../../assets/solidcat/coats/tuxedo.json"),
    include_str!("../../../assets/solidcat/coats/calico.json"),
];
fn keys(map: &Map<String, Value>, allowed: &[&str], prefix: &str) -> Result<(), String> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{prefix}{key}: unknown field"));
        }
    }
    Ok(())
}
fn colour(value: Option<&Value>, field: &str, nullable: bool) -> Result<[f32; 4], String> {
    if nullable && value == Some(&Value::Null) {
        return Ok([0.; 4]);
    }
    let s = value.and_then(Value::as_str).ok_or_else(|| format!("{field}: use a colour like #a85a1c"))?;
    if s.len() != 7 || !s.starts_with('#') || !s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err(format!("{field}: use a colour like #a85a1c"));
    }
    let mut rgba = [1.; 4];
    for (i, slot) in rgba.iter_mut().take(3).enumerate() {
        *slot = u8::from_str_radix(&s[1 + i * 2..3 + i * 2], 16).map_err(|_| format!("{field}: invalid colour"))? as f32 / 255.;
    }
    Ok(rgba)
}
impl Coat {
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > 8192 {
            return Err("coat: file exceeds 8 KiB".into());
        }
        let v: Value = serde_json::from_str(text).map_err(|e| format!("coat: {}", e.to_string().replace(['\n', '\r'], " ")))?;
        let m = v.as_object().ok_or("coat: expected a JSON object")?;
        keys(m, &["solidcat_coat", "name", "fur", "stripes", "belly", "paws", "blaze", "eyes", "tail_tip", "ear_inner", "markings"], "")?;
        let version = m.get("solidcat_coat").and_then(Value::as_u64).ok_or("solidcat_coat: expected integer 1")?;
        if version > 1 {
            return Err("solidcat_coat: This coat needs a newer SolidCat".into());
        }
        if version != 1 {
            return Err("solidcat_coat: expected 1".into());
        }
        let name = m.get("name").and_then(Value::as_str).ok_or("name: expected text")?;
        if !(1..=40).contains(&name.chars().count()) || name.chars().any(char::is_control) {
            return Err("name: use 1..40 printable characters".into());
        }
        let mut palette = [[0.; 4]; 16];
        for (i, field) in ["fur", "stripes", "belly", "paws", "blaze", "eyes", "tail_tip", "ear_inner"].iter().enumerate() {
            palette[i] = colour(m.get(*field), field, matches!(*field, "stripes" | "blaze" | "tail_tip"))?;
        }
        let markings = m.get("markings").and_then(Value::as_array).ok_or("markings: expected an array")?;
        if markings.len() > 3 {
            return Err("markings: at most 3 items".into());
        }
        for (i, mark) in markings.iter().enumerate() {
            let prefix = format!("markings[{i}].");
            let m = mark.as_object().ok_or_else(|| format!("{prefix}expected an object"))?;
            keys(m, &["shape", "region", "at", "size", "colour"], &prefix)?;
            let shape = match m.get("shape").and_then(Value::as_str) {
                Some("patch") => 0.,
                Some("band") => 4.,
                _ => return Err(format!("{prefix}shape: use patch or band")),
            };
            let region = match m.get("region").and_then(Value::as_str) {
                Some("head") => 0.,
                Some("body") => 1.,
                Some("legs") => 2.,
                Some("tail") => 3.,
                _ => return Err(format!("{prefix}region: use head, body, legs or tail")),
            };
            let at = m.get("at").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or_else(|| format!("{prefix}at: expected [u, v]"))?;
            let number = |v: Option<&Value>, field: &str, min: f64| -> Result<f32, String> {
                v.and_then(Value::as_f64)
                    .filter(|n| n.is_finite() && (min..=1.).contains(n))
                    .map(|n| n as f32)
                    .ok_or_else(|| format!("{prefix}{field}: expected {min}..1"))
            };
            palette[8 + i] = colour(m.get("colour"), &format!("{prefix}colour"), false)?;
            palette[11 + i] =
                [number(at.first(), "at[0]", 0.)?, number(at.get(1), "at[1]", 0.)?, number(m.get("size"), "size", 0.05)?, shape + region];
        }
        palette[14] = [1., 0., 0., 0.];
        Ok(Self { name: name.into(), palette })
    }
    pub fn palette(&self) -> [[f32; 4]; 16] {
        self.palette
    }
    pub fn selected(id: &str, json: &str) -> Result<Self, String> {
        match id {
            "default" => Ok(Self::default()),
            "tabby" => Self::parse(EXAMPLES[1]),
            "tuxedo" => Self::parse(EXAMPLES[2]),
            "calico" => Self::parse(EXAMPLES[3]),
            "file" => Self::parse(json),
            _ => Err("cat_coat: unknown coat".into()),
        }
    }
}
impl Default for Coat {
    fn default() -> Self {
        // Literal fallback keeps startup safe even if an embedded example is accidentally edited.
        let mut coat = Self::parse(EXAMPLES[0]).unwrap_or(Self { name: "Default".into(), palette: [[0.; 4]; 16] });
        coat.palette[14] = [1., 1., 0., 0.];
        coat
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coat_contract() {
        for text in EXAMPLES {
            assert!(Coat::parse(text).is_ok());
        }
        assert_eq!(Coat::default().palette()[14][1], 1.);
        assert_ne!(Coat::selected("tuxedo", "").unwrap().palette(), Coat::default().palette());
        for (from, to, field) in [
            ("\"solidcat_coat\": 1", "\"solidcat_coat\": 2", "solidcat_coat"),
            ("\"fur\": \"#f3a052\"", "\"fur\": \"#zzz\"", "fur"),
            ("\"name\"", "\"unknown\"", "unknown"),
        ] {
            let e = Coat::parse(&EXAMPLES[0].replace(from, to)).unwrap_err();
            assert!(e.contains(field));
            assert!(!e.contains('\n'));
        }
        assert!(Coat::parse(&" ".repeat(8193)).is_err());
    }
}
