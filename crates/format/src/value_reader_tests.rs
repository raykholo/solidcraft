//! The reader against the ones it replaces: `serde_json`'s own and `serde_path_to_error`'s. Every
//! type here reads every value here, and the result, the error's words and its path must agree.

use std::collections::BTreeMap;
use std::fmt::Debug;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json, value::RawValue};

use super::{from_ref, from_value, located};

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Plain {
    name: String,
    #[serde(default)]
    count: u8,
    size: Option<Size>,
    #[serde(default)]
    items: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct Size {
    x: f64,
    #[serde(default)]
    y: i32,
}

#[derive(Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Word {
    One,
    Two,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum Choice {
    One,
    Wrapped(Size),
    Pair(u8, String),
    Fields { a: bool, b: Option<char> },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(dead_code)]
enum Tagged {
    One,
    Wrapped(Size),
    Fields { a: bool, items: Vec<u8> },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", content = "value")]
#[allow(dead_code)]
enum Beside {
    One,
    Size(Size),
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
#[allow(dead_code)]
enum Any {
    Number(i64),
    Size(Size),
    Words(Vec<Word>),
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Flat {
    name: String,
    #[serde(flatten)]
    size: Size,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
struct Id(u32);

#[derive(Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
struct Label(String);

#[derive(Debug, Deserialize)]
struct Unit;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Triple(u8, Option<Size>, String);

/// Refuses a value after reading it, as the commands' own parameter types do.
#[derive(Debug)]
#[allow(dead_code)]
struct Checked(Value);

impl<'de> Deserialize<'de> for Checked {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_object() { Ok(Self(value)) } else { Err(D::Error::custom("must be a table")) }
    }
}

/// Goes on after an error, whose place is then the one a later error is given.
#[derive(Debug)]
#[allow(dead_code)]
struct Lenient(Option<Size>);

impl<'de> Deserialize<'de> for Lenient {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self(Size::deserialize(d).ok()))
    }
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Mixed {
    #[serde(default)]
    items: Vec<Lenient>,
    #[serde(default)]
    size: Option<Checked>,
    count: u8,
}

/// A map key read as a floating point number, which a path can't name.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Real(u64);

impl<'de> Deserialize<'de> for Real {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        f64::deserialize(d).map(|x| Self(x.to_bits()))
    }
}

fn values() -> Vec<Value> {
    let mut values = vec![
        json!(null),
        json!(true),
        json!(0),
        json!(7),
        json!(300),
        json!(-5),
        json!(1.5),
        json!(-0.0),
        json!(1e300),
        json!(u64::MAX),
        json!(""),
        json!("x"),
        json!("one"),
        json!("three"),
        json!("wrapped"),
        json!("pair"),
        json!("fields"),
        json!([]),
        json!([1, 2, 3]),
        json!([1, 2, 300]),
        json!([1.5, 2]),
        json!([1.5, 2, 3]),
        json!(["one", "two"]),
        json!(["one", "three"]),
        json!([5, {"x": 1}, "text"]),
        json!([5, {"x": "1"}, "text"]),
        json!([5, null]),
        json!([5, null, "text", 4]),
        json!(["n", 3, [1.0, 2], ["one"]]),
        json!([{"x": 1.0}, {"x": "far"}]),
        json!([{"size": {"x": 1.0, "z": 2}}]),
        json!({}),
        json!({"name": "a"}),
        json!({"name": 4}),
        json!({"name": "a", "count": 300}),
        json!({"name": "a", "count": -1, "size": {"x": "no"}}),
        json!({"name": "a", "size": null, "items": null}),
        json!({"name": "a", "size": {"x": 1, "y": 2}}),
        json!({"name": "a", "size": {"y": 2}}),
        json!({"name": "a", "size": {"x": 1, "y": 2.5}}),
        json!({"name": "a", "size": {"x": 1, "w": 2.5}}),
        json!({"name": "a", "size": [1.0, 2]}),
        json!({"name": "a", "size": [1.0, 2, 3, 4]}),
        json!({"name": "a", "x": 1, "more": [1, {"k": null}]}),
        json!({"x": 1, "y": 99_999_999_999_i64}),
        json!({"type": "one"}),
        json!({"type": "One", "value": 1}),
        json!({"type": "Size", "value": {"x": 1}}),
        json!({"type": "Size", "value": {"x": []}}),
        json!({"type": "wrapped", "x": 1}),
        json!({"type": "fields", "a": true, "items": [1, 2, 300]}),
        json!({"type": 5}),
        json!({"one": null}),
        json!({"one": 1}),
        json!({"one": 1, "two": 2}),
        json!({"two": 300, "one": 1}),
        json!({"true": 1, "false": 300}),
        json!({"true": 1, "yes": 2}),
        json!({".": 300}),
        json!({"a.b": {"x": 300}}),
        json!({"count": 300}),
        json!({"items": [{"x": 1}, {"x": "no"}, 5], "count": 300}),
        json!({"items": [{"x": "no"}], "count": 3}),
        json!({"items": [{"x": 1}], "size": 4, "count": 300}),
        json!({"items": [{"x": "no"}], "size": 4}),
    ];
    for held in
        [json!(null), json!({"x": 1}), json!({"x": "1"}), json!([1, "b"]), json!([1, 2]), json!([1, "b", 3]), json!([]), json!("text"), json!(300)]
    {
        for name in ["one", "wrapped", "pair", "fields", "three"] {
            values.push(json!({ name: held }));
            values.push(json!({"name": "a", "items": ["one", { name: held }]}));
        }
    }
    for fields in [json!({"a": true, "b": "c"}), json!({"a": true, "b": "long"}), json!({"a": 1}), json!({"b": null})] {
        values.push(json!({"fields": fields}));
        values.push(json!({"name": "a", "items": [{"fields": fields}]}));
    }
    // Keys that are numbers, or nearly.
    for key in ["0", "7", "-0", "-5", "300", "007", "1.5", "1.", "1e2", "12x", "12 ", " 12", "+1", "-", "", "x", "18446744073709551616", "1 2"] {
        values.push(json!({ key: 1 }));
        values.push(json!({ key: 300 }));
        values.push(json!({ key: "text" }));
    }
    values
}

#[track_caller]
fn same<T: DeserializeOwned + Debug>() {
    let show = |r: Result<T, serde_json::Error>| r.map(|t| format!("{t:?}")).map_err(|e| e.to_string());
    let kind = std::any::type_name::<T>();
    for value in values() {
        let old = show(serde_json::from_value::<T>(value.clone()));
        assert_eq!(show(from_ref::<T>(&value)), old, "{kind} from {value}");
        assert_eq!(show(from_value::<T>(value.clone())), old, "{kind} from {value}");

        let old = serde_path_to_error::deserialize::<_, T>(&value);
        match (located::<T>(&value), old) {
            (Ok(new), Ok(old)) => assert_eq!(format!("{new:?}"), format!("{old:?}"), "{kind} from {value}"),
            (Err(new), Err(old)) => {
                assert_eq!(new.error.to_string(), old.inner().to_string(), "{kind} from {value}");
                let path = old.path().to_string();
                assert_eq!(new.path, if path == "." { "" } else { path.as_str() }, "{kind} from {value}");
                if path != "." {
                    assert_eq!(new.to_string(), old.to_string(), "{kind} from {value}");
                }
            }
            (new, old) => panic!("{kind} from {value}: {new:?}, but it was {old:?}"),
        }
    }
}

#[test]
fn every_type_reads_every_value_as_before() {
    same::<Value>();
    same::<()>();
    same::<bool>();
    same::<u8>();
    same::<i64>();
    same::<u64>();
    same::<i128>();
    same::<f32>();
    same::<f64>();
    same::<char>();
    same::<String>();
    same::<Option<u8>>();
    same::<Vec<u8>>();
    same::<[f64; 2]>();
    same::<(u8, String)>();
    same::<Plain>();
    same::<Vec<Plain>>();
    same::<Size>();
    same::<Vec<Size>>();
    same::<Word>();
    same::<Choice>();
    same::<Tagged>();
    same::<Beside>();
    same::<Any>();
    same::<Flat>();
    same::<Id>();
    same::<Label>();
    same::<Unit>();
    same::<Triple>();
    same::<Checked>();
    same::<Mixed>();
    same::<serde::de::IgnoredAny>();
}

#[test]
fn every_kind_of_key_reads_as_before() {
    same::<BTreeMap<String, u8>>();
    same::<BTreeMap<u8, u8>>();
    same::<BTreeMap<u64, u8>>();
    same::<BTreeMap<i64, u8>>();
    same::<BTreeMap<i128, u8>>();
    same::<BTreeMap<bool, u8>>();
    same::<BTreeMap<char, u8>>();
    same::<BTreeMap<Real, u8>>();
    same::<BTreeMap<Word, u8>>();
    same::<BTreeMap<Id, u8>>();
    same::<BTreeMap<Label, u8>>();
    same::<BTreeMap<Option<String>, u8>>();
    same::<BTreeMap<String, BTreeMap<u8, Size>>>();
}

/// Text a type borrows from the value, and the raw text of a value, come through too.
#[test]
fn borrowed_and_raw_values_read() {
    let value = json!({"a": ["x", "y"], "n": {"b": [1, 2.5, null]}});
    let borrowed: BTreeMap<&str, serde::de::IgnoredAny> = from_ref(&value).unwrap();
    assert_eq!(borrowed.into_keys().collect::<Vec<_>>(), ["a", "n"]);
    let texts: Vec<&str> = from_ref(&value["a"]).unwrap();
    assert_eq!(texts, ["x", "y"]);
    let raw: BTreeMap<String, Box<RawValue>> = from_ref(&value).unwrap();
    assert_eq!(raw["n"].get(), r#"{"b":[1,2.5,null]}"#);
}
