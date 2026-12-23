//! The one reader of types from a JSON [`Value`], which also knows where in the value an error is.
//!
//! A type's `Deserialize` code is generated again for every kind of deserializer it is read
//! through. Reading with `serde_json::from_value` (an owned value), with `T::deserialize(&value)`
//! (a borrowed one) and with a wrapper that records the path of an error (`serde_path_to_error`)
//! made three copies of every type's reader, or more: many megabytes of the browser app. Here
//! all of them are [`Reader`], one deserializer that is not generic, so a type read from a `Value`
//! has one reader however many callers it has. Read a `Value` with these functions, not with
//! `serde_json::from_value` or `T::deserialize(value)`.
//!
//! What is accepted, every error's words and every path are those of `serde_json` 1 and
//! `serde_path_to_error` 0.1 (`value_reader_tests.rs` compares them).

use std::borrow::Borrow;
use std::cell::{Cell, RefCell};
use std::fmt;

use serde::Deserialize;
use serde::de::value::{BorrowedStrDeserializer, StrDeserializer, StringDeserializer};
use serde::de::{self, DeserializeOwned, DeserializeSeed, Deserializer, Error as _, Expected, IntoDeserializer, Unexpected, Visitor};
use serde_json::{Error, Map, Value};

/// The name `serde_json` gives the newtype it reads a `RawValue` through.
const RAW_VALUE: &str = "$serde_json::private::RawValue";

/// An error reading a value, and where in the value it is.
#[derive(Debug)]
pub struct Located {
    /// Where, as `items[2].size.x`; empty for the whole value.
    pub path: String,
    /// The error `serde_json` gives.
    pub error: Error,
}

impl fmt::Display for Located {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // A path of nothing but keys that aren't text says nothing.
        if self.path.split('.').any(|part| !part.is_empty() && part != "?") {
            write!(f, "{}: ", self.path)?;
        }
        fmt::Display::fmt(&self.error, f)
    }
}

impl std::error::Error for Located {}

/// `value` as a `T`: what `serde_json::from_value` gives, its errors included.
pub fn from_value<T: DeserializeOwned>(value: Value) -> Result<T, Error> {
    from_ref(&value)
}

/// A value or a borrowed one as a `T`: what `T::deserialize(value)` gives.
pub fn of<T: DeserializeOwned>(value: impl Borrow<Value>) -> Result<T, Error> {
    from_ref(value.borrow())
}

/// `value` as a `T`, without taking or cloning it.
pub fn from_ref<'de, T: Deserialize<'de>>(value: &'de Value) -> Result<T, Error> {
    located(value).map_err(|e| e.error)
}

/// `value` as a `T`, or the error with its place in `value`.
pub fn located<'de, T: Deserialize<'de>>(value: &'de Value) -> Result<T, Located> {
    let first = RefCell::new(None);
    let at = At { parent: None, step: Step::Root, first: &first };
    T::deserialize(Reader { value, at: &at }).map_err(|error| Located { path: first.take().unwrap_or_default(), error })
}

/// A place in the value being read: the step from its parent, up to the whole value.
struct At<'a> {
    parent: Option<&'a At<'a>>,
    step: Step<'a>,
    /// The path of the first error, which is the one reported.
    first: &'a RefCell<Option<String>>,
}

#[derive(Clone, Copy)]
enum Step<'a> {
    Root,
    Item(usize),
    /// An object's key, or an enum's variant.
    Key(&'a str),
    /// A key that was not read as text or a whole number.
    Unknown,
}

impl<'a> At<'a> {
    fn child(&'a self, step: Step<'a>) -> At<'a> {
        At { parent: Some(self), step, first: self.first }
    }

    /// `error`, which came up here, its place kept when it is the first.
    #[cold]
    #[inline(never)]
    fn note(&self, error: Error) -> Error {
        if let Ok(mut first) = self.first.try_borrow_mut()
            && first.is_none()
        {
            *first = Some(self.path());
        }
        error
    }

    fn path(&self) -> String {
        let mut steps = Vec::new();
        let mut at = Some(self);
        while let Some(here) = at {
            steps.push(here.step);
            at = here.parent;
        }
        let mut path = String::new();
        let mut separator = "";
        for step in steps.into_iter().rev() {
            match step {
                Step::Root => continue,
                Step::Item(index) => path.push_str(&format!("[{index}]")),
                Step::Key(key) => {
                    path.push_str(separator);
                    path.push_str(key);
                }
                Step::Unknown => {
                    path.push_str(separator);
                    path.push('?');
                }
            }
            separator = ".";
        }
        // As a path of no steps is written, so it reads as the whole value.
        if path == "." { String::new() } else { path }
    }
}

/// A value at its place: the deserializer.
#[derive(Clone, Copy)]
struct Reader<'de, 'a> {
    value: &'de Value,
    at: &'a At<'a>,
}

fn unexpected(value: &Value) -> Unexpected<'_> {
    match value {
        Value::Null => Unexpected::Unit,
        Value::Bool(b) => Unexpected::Bool(*b),
        Value::Number(n) => match (n.as_u64(), n.as_i64(), n.as_f64()) {
            (Some(n), _, _) => Unexpected::Unsigned(n),
            (_, Some(n), _) => Unexpected::Signed(n),
            (_, _, Some(n)) => Unexpected::Float(n),
            _ => Unexpected::Other("number"),
        },
        Value::String(s) => Unexpected::Str(s),
        Value::Array(_) => Unexpected::Seq,
        Value::Object(_) => Unexpected::Map,
    }
}

#[cold]
#[inline(never)]
fn wrong_type(value: &Value, expected: &dyn Expected) -> Error {
    Error::invalid_type(unexpected(value), expected)
}

#[cold]
#[inline(never)]
fn left_over(len: usize, of: &'static str) -> Error {
    Error::invalid_length(len, &of)
}

fn read_items<'de, V: Visitor<'de>>(items: &'de [Value], at: &At<'_>, visitor: V) -> Result<V::Value, Error> {
    let mut access = Items { rest: items.iter(), index: 0, at };
    let read = visitor.visit_seq(&mut access)?;
    if access.rest.len() == 0 { Ok(read) } else { Err(left_over(items.len(), "fewer elements in array")) }
}

fn read_fields<'de, V: Visitor<'de>>(fields: &'de Map<String, Value>, at: &At<'_>, visitor: V) -> Result<V::Value, Error> {
    let mut access = Fields { rest: fields.iter(), next: None, key: Cell::new(None), at };
    let read = visitor.visit_map(&mut access)?;
    if access.rest.len() == 0 { Ok(read) } else { Err(left_over(fields.len(), "fewer elements in map")) }
}

impl<'de> Reader<'de, '_> {
    fn any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Null => visitor.visit_unit(),
            Value::Bool(b) => visitor.visit_bool(*b),
            Value::Number(n) => n.deserialize_any(visitor),
            Value::String(s) => visitor.visit_borrowed_str(s),
            Value::Array(items) => read_items(items, self.at, visitor),
            Value::Object(fields) => read_fields(fields, self.at, visitor),
        }
    }

    fn number<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Number(n) => n.deserialize_any(visitor),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    fn text<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::String(s) => visitor.visit_borrowed_str(s),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    fn list<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Array(items) => read_items(items, self.at, visitor),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    /// The variant's name and what it holds: `"name"` or `{"name": value}`.
    fn variant(self) -> Result<Variant<'de>, Error> {
        match self.value {
            Value::String(name) => Ok(Variant { name, value: None }),
            Value::Object(fields) => {
                let mut fields = fields.iter();
                match (fields.next(), fields.next()) {
                    (Some((name, value)), None) => Ok(Variant { name, value: Some(value) }),
                    _ => Err(Error::invalid_value(Unexpected::Map, &"map with a single key")),
                }
            }
            other => Err(wrong_type(other, &"string or map")),
        }
    }
}

macro_rules! read_as {
    ($($method:ident => $read:ident),* $(,)?) => {
        $(fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            self.$read(visitor)
        })*
    };
}

impl<'de> Deserializer<'de> for Reader<'de, '_> {
    type Error = Error;

    read_as! {
        deserialize_i8 => number, deserialize_i16 => number, deserialize_i32 => number, deserialize_i64 => number, deserialize_i128 => number,
        deserialize_u8 => number, deserialize_u16 => number, deserialize_u32 => number, deserialize_u64 => number, deserialize_u128 => number,
        deserialize_f32 => number, deserialize_f64 => number,
        deserialize_char => text, deserialize_str => text, deserialize_string => text, deserialize_identifier => text,
        deserialize_seq => list,
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.any(visitor).map_err(|e| self.at.note(e))
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Bool(b) => visitor.visit_bool(*b),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::String(s) => visitor.visit_borrowed_str(s),
            Value::Array(items) => read_items(items, self.at, visitor),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
        .map_err(|e| self.at.note(e))
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Null => visitor.visit_unit(),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, _: &'static str, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Error> {
        if name == RAW_VALUE { visitor.visit_map(RawText(Some(self.value.to_string()))) } else { visitor.visit_newtype_struct(self) }
            .map_err(|e| self.at.note(e))
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        self.list(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(self, _: &'static str, _: usize, visitor: V) -> Result<V::Value, Error> {
        self.list(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Object(fields) => read_fields(fields, self.at, visitor),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    fn deserialize_struct<V: Visitor<'de>>(self, _: &'static str, _: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Array(items) => read_items(items, self.at, visitor),
            Value::Object(fields) => read_fields(fields, self.at, visitor),
            other => Err(wrong_type(other, &visitor)),
        }
        .map_err(|e| self.at.note(e))
    }

    fn deserialize_enum<V: Visitor<'de>>(self, _: &'static str, _: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        self.variant().and_then(|variant| visitor.visit_enum(Choice { variant, at: self.at })).map_err(|e| self.at.note(e))
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit().map_err(|e| self.at.note(e))
    }
}

struct Items<'de, 'a> {
    rest: std::slice::Iter<'de, Value>,
    index: usize,
    at: &'a At<'a>,
}

impl<'de> de::SeqAccess<'de> for Items<'de, '_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Error> {
        let Some(value) = self.rest.next() else { return Ok(None) };
        let at = self.at.child(Step::Item(self.index));
        self.index += 1;
        seed.deserialize(Reader { value, at: &at }).map(Some).map_err(|e| at.note(e))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.rest.len())
    }
}

struct Fields<'de, 'a> {
    rest: serde_json::map::Iter<'de>,
    next: Option<&'de Value>,
    /// The key last read, when it was read as text, a whole number or a truth value.
    key: Cell<Option<&'de str>>,
    at: &'a At<'a>,
}

impl<'de> Fields<'de, '_> {
    fn step(&self) -> Step<'de> {
        self.key.take().map_or(Step::Unknown, Step::Key)
    }
}

impl<'de> de::MapAccess<'de> for Fields<'de, '_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        let Some((text, value)) = self.rest.next() else { return Ok(None) };
        self.next = Some(value);
        seed.deserialize(Key { text, read: Some(&self.key) }).map(Some).map_err(|e| self.at.child(self.step()).note(e))
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        let at = self.at.child(self.step());
        let Some(value) = self.next.take() else { return Err(self.at.note(Error::custom("value is missing"))) };
        seed.deserialize(Reader { value, at: &at }).map_err(|e| at.note(e))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.rest.len())
    }
}

/// An object's key: text, or a number or truth value written as text.
struct Key<'de, 'a> {
    text: &'de str,
    /// Where the key goes once it is read, for the path of an error in its value. `None` inside a
    /// newtype or an option, whose keys a path gives as `?`.
    read: Option<&'a Cell<Option<&'de str>>>,
}

impl<'de> Key<'de, '_> {
    fn was_read_as(&self, text: Option<&'de str>) {
        if let (Some(read), Some(text)) = (self.read, text) {
            read.set(Some(text));
        }
    }

    fn inner(&self) -> Key<'de, 'de> {
        Key { text: self.text, read: None }
    }
}

/// The error `serde_json` gives a key that should be a number and isn't; only it can make one.
#[cold]
#[inline(never)]
fn not_numeric() -> Error {
    let keyed = Value::Object(Map::from_iter([("x".to_string(), Value::Null)]));
    match std::collections::BTreeMap::<u64, ()>::deserialize(&keyed) {
        Err(error) => error,
        Ok(_) => Error::custom("invalid value: expected key to be a number in quotes"),
    }
}

/// The whole number `text` starts with, when that is what a JSON reader takes from it (`12`, not
/// `1.5`, `012`, or a number past 64 bits).
fn whole_number(text: &str) -> Option<&str> {
    let sign = usize::from(text.starts_with('-'));
    let digits = text.bytes().skip(sign).take_while(u8::is_ascii_digit).count();
    let (number, rest) = text.split_at_checked(sign + digits)?;
    let canonical = number.parse::<u64>().is_ok_and(|n| n.to_string() == number) || number.parse::<i64>().is_ok_and(|n| n.to_string() == number);
    (canonical && !rest.starts_with(['.', 'e', 'E'])).then_some(number)
}

macro_rules! numeric_key {
    ($($method:ident),*) => {
        $(fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            if !self.text.starts_with(|c: char| c == '-' || c.is_ascii_digit()) {
                return Err(not_numeric());
            }
            self.was_read_as(whole_number(self.text));
            let mut json = serde_json::Deserializer::from_str(self.text);
            let number = json.$method(visitor)?;
            // `end` passes over blanks, which a key may not have either.
            if json.end().is_err() || !self.text.ends_with(|c: char| c.is_ascii_digit()) { Err(not_numeric()) } else { Ok(number) }
        })*
    };
}

macro_rules! text_key {
    ($($method:ident($($arg:ty),*)),* $(,)?) => {
        $(fn $method<V: Visitor<'de>>(self, $(_: $arg,)* visitor: V) -> Result<V::Value, Error> {
            self.deserialize_any(visitor)
        })*
    };
}

impl<'de> Deserializer<'de> for Key<'de, '_> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.was_read_as(Some(self.text));
        visitor.visit_borrowed_str(self.text)
    }

    numeric_key!(
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_i128,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
        deserialize_u128,
        deserialize_f32,
        deserialize_f64
    );

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let value = match self.text {
            "true" => true,
            "false" => false,
            other => return Err(Error::invalid_type(Unexpected::Str(other), &visitor)),
        };
        self.was_read_as(Some(self.text));
        visitor.visit_bool(value)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self.inner())
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, _: &'static str, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self.inner())
    }

    fn deserialize_enum<V: Visitor<'de>>(self, name: &'static str, variants: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        BorrowedStrDeserializer::new(self.text).deserialize_enum(name, variants, visitor)
    }

    text_key! {
        deserialize_char(), deserialize_str(), deserialize_string(), deserialize_bytes(), deserialize_byte_buf(), deserialize_unit(),
        deserialize_unit_struct(&'static str), deserialize_seq(), deserialize_tuple(usize), deserialize_tuple_struct(&'static str, usize),
        deserialize_map(), deserialize_struct(&'static str, &'static [&'static str]), deserialize_identifier(), deserialize_ignored_any(),
    }
}

struct Variant<'de> {
    name: &'de str,
    value: Option<&'de Value>,
}

/// An enum's variant, before (`EnumAccess`) and after (`VariantAccess`) its name is read.
struct Choice<'de, 'a> {
    variant: Variant<'de>,
    at: &'a At<'a>,
}

impl<'de> de::EnumAccess<'de> for Choice<'de, '_> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), Error> {
        let name: StrDeserializer<'_, Error> = self.variant.name.into_deserializer();
        let read = seed.deserialize(name).map_err(|e| self.at.note(e))?;
        Ok((read, self))
    }
}

#[cold]
#[inline(never)]
fn wrong_variant(value: Option<&Value>, expected: &'static str) -> Error {
    Error::invalid_type(value.map_or(Unexpected::UnitVariant, unexpected), &expected)
}

impl<'de> de::VariantAccess<'de> for Choice<'de, '_> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        let at = self.at.child(Step::Key(self.variant.name));
        match self.variant.value {
            Some(value) => <()>::deserialize(Reader { value, at: &at }),
            None => Ok(()),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        let at = self.at.child(Step::Key(self.variant.name));
        match self.variant.value {
            Some(value) => seed.deserialize(Reader { value, at: &at }),
            None => Err(wrong_variant(None, "newtype variant")),
        }
        .map_err(|e| at.note(e))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        let at = self.at.child(Step::Key(self.variant.name));
        match self.variant.value {
            Some(Value::Array(items)) if items.is_empty() => visitor.visit_unit(),
            Some(Value::Array(items)) => read_items(items, &at, visitor),
            other => Err(wrong_variant(other, "tuple variant")),
        }
        .map_err(|e| at.note(e))
    }

    fn struct_variant<V: Visitor<'de>>(self, _: &'static [&'static str], visitor: V) -> Result<V::Value, Error> {
        let at = self.at.child(Step::Key(self.variant.name));
        match self.variant.value {
            Some(Value::Object(fields)) => read_fields(fields, &at, visitor),
            other => Err(wrong_variant(other, "struct variant")),
        }
        .map_err(|e| at.note(e))
    }
}

/// A value's JSON text, as `serde_json` hands it to a `RawValue`.
struct RawText(Option<String>);

impl<'de> de::MapAccess<'de> for RawText {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        if self.0.is_none() {
            return Ok(None);
        }
        seed.deserialize(BorrowedStrDeserializer::new(RAW_VALUE)).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        let text: StringDeserializer<Error> = self.0.take().unwrap_or_default().into_deserializer();
        seed.deserialize(text)
    }
}

#[cfg(test)]
#[path = "value_reader_tests.rs"]
mod tests;
