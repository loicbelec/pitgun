//! Typed validation without retaining a second value tree. Sequences retain
//! only their first refusal; maps retain keys and child refusal summaries so
//! sorted traversal and duplicate-key replacement match the original validator.
//!
//! A validation refusal is an Ok payload, not a Serde error: serialization must
//! finish first, because any later custom serialization error takes precedence
//! over validation, just as with serde_value::to_value followed by validation.

use super::{CanonicalJsonError, validate_nfc, validate_signed_integer, validate_unsigned_integer};
use serde::ser::{self, Serialize};
use serde_value::{SerializerError, Value};
use std::collections::BTreeMap;

type Report = Result<(), CanonicalJsonError>;

pub(super) fn validate<T: Serialize + ?Sized>(value: &T) -> Report {
    value
        .serialize(Validator { path: "$".into() })
        .map_err(CanonicalJsonError::ValueSerialization)?
}

struct Validator {
    path: String,
}

impl Validator {
    fn sequence(self) -> Sequence {
        Sequence {
            path: self.path,
            index: 0,
            first: Ok(()),
            outer_error: None,
        }
    }

    fn map(self) -> Mapping {
        Mapping {
            path: self.path,
            entries: BTreeMap::new(),
            key: None,
            outer_error: None,
        }
    }

    fn variant(self, variant: &str) -> (Self, Option<CanonicalJsonError>) {
        let error = validate_nfc(variant, &format!("{}.<key>", self.path)).err();
        (
            Self {
                path: format!("{}.{variant}", self.path),
            },
            error,
        )
    }
}

macro_rules! unsigned {
    ($name:ident, $ty:ty) => {
        fn $name(self, value: $ty) -> Result<Report, SerializerError> {
            Ok(validate_unsigned_integer(u64::from(value), &self.path))
        }
    };
}
macro_rules! signed {
    ($name:ident, $ty:ty) => {
        fn $name(self, value: $ty) -> Result<Report, SerializerError> {
            Ok(validate_signed_integer(i64::from(value), &self.path))
        }
    };
}

impl ser::Serializer for Validator {
    type Ok = Report;
    type Error = SerializerError;
    type SerializeSeq = Sequence;
    type SerializeTuple = Sequence;
    type SerializeTupleStruct = Sequence;
    type SerializeTupleVariant = Sequence;
    type SerializeMap = Mapping;
    type SerializeStruct = Mapping;
    type SerializeStructVariant = Mapping;

    signed!(serialize_i8, i8);
    signed!(serialize_i16, i16);
    signed!(serialize_i32, i32);
    signed!(serialize_i64, i64);
    unsigned!(serialize_u8, u8);
    unsigned!(serialize_u16, u16);
    unsigned!(serialize_u32, u32);
    unsigned!(serialize_u64, u64);
    // Keep Serde's default unsupported i128/u128 behavior, as serde-value does.
    fn serialize_bool(self, _: bool) -> Result<Report, SerializerError> {
        Ok(Ok(()))
    }
    fn serialize_f32(self, value: f32) -> Result<Report, SerializerError> {
        Ok(if value.is_finite() {
            Ok(())
        } else {
            Err(CanonicalJsonError::NonFiniteNumber { path: self.path })
        })
    }
    fn serialize_f64(self, value: f64) -> Result<Report, SerializerError> {
        Ok(if value.is_finite() {
            Ok(())
        } else {
            Err(CanonicalJsonError::NonFiniteNumber { path: self.path })
        })
    }
    fn serialize_char(self, value: char) -> Result<Report, SerializerError> {
        Ok(validate_nfc(&value.to_string(), &self.path))
    }
    fn serialize_str(self, value: &str) -> Result<Report, SerializerError> {
        Ok(validate_nfc(value, &self.path))
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<Report, SerializerError> {
        Ok(Ok(()))
    }
    fn serialize_none(self) -> Result<Report, SerializerError> {
        Ok(Ok(()))
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Report, SerializerError> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<Report, SerializerError> {
        Ok(Ok(()))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Report, SerializerError> {
        Ok(Ok(()))
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Report, SerializerError> {
        Ok(validate_nfc(variant, &self.path))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<Report, SerializerError> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Report, SerializerError> {
        let (validator, error) = self.variant(variant);
        let report = value.serialize(validator)?;
        Ok(error.map_or(report, Err))
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Sequence, SerializerError> {
        Ok(self.sequence())
    }
    fn serialize_tuple(self, _: usize) -> Result<Sequence, SerializerError> {
        Ok(self.sequence())
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Sequence, SerializerError> {
        Ok(self.sequence())
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<Sequence, SerializerError> {
        let (validator, error) = self.variant(variant);
        let mut seq = validator.sequence();
        seq.outer_error = error;
        Ok(seq)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Mapping, SerializerError> {
        Ok(self.map())
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Mapping, SerializerError> {
        Ok(self.map())
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<Mapping, SerializerError> {
        let (validator, error) = self.variant(variant);
        let mut map = validator.map();
        map.outer_error = error;
        Ok(map)
    }
}

struct Sequence {
    path: String,
    index: usize,
    first: Report,
    outer_error: Option<CanonicalJsonError>,
}

impl Sequence {
    fn element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializerError> {
        let report = value.serialize(Validator {
            path: format!("{}[{}]", self.path, self.index),
        })?;
        self.index += 1;
        if self.first.is_ok() {
            self.first = report;
        }
        Ok(())
    }
    fn finish(self) -> Report {
        self.outer_error.map_or(self.first, Err)
    }
}

macro_rules! sequence {
    ($trait:ident, $method:ident) => {
        impl ser::$trait for Sequence {
            type Ok = Report;
            type Error = SerializerError;
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializerError> {
                self.element(value)
            }
            fn end(self) -> Result<Report, SerializerError> {
                Ok(self.finish())
            }
        }
    };
}
sequence!(SerializeSeq, serialize_element);
sequence!(SerializeTuple, serialize_element);
sequence!(SerializeTupleStruct, serialize_field);
sequence!(SerializeTupleVariant, serialize_field);

struct Mapping {
    path: String,
    // Only keys and first-refusal summaries, never valid child values/histories.
    entries: BTreeMap<Value, Report>,
    key: Option<Value>,
    outer_error: Option<CanonicalJsonError>,
}

impl Mapping {
    fn value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializerError> {
        let path = match self.key.as_ref() {
            Some(Value::String(key)) => format!("{}.{key}", self.path),
            Some(Value::Char(key)) => format!("{}.{key}", self.path),
            _ => self.path.clone(), // Invalid key wins over its child validation.
        };
        let report = value.serialize(Validator { path })?;
        // Same Serde map protocol as the reference serializer. A custom serializer
        // must provide a key; serialization failures above still take precedence.
        let key = self
            .key
            .take()
            .expect("serialize_value called before serialize_key");
        self.entries.insert(key, report);
        Ok(())
    }
    fn field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), SerializerError> {
        self.key = Some(Value::String(key.into()));
        self.value(value)
    }
    fn finish(self) -> Report {
        if let Some(error) = self.outer_error {
            return Err(error);
        }
        for (key, report) in self.entries {
            let key = match key {
                Value::String(key) => key,
                Value::Char(key) => key.to_string(),
                _ => return Err(CanonicalJsonError::InvalidMapKey { path: self.path }),
            };
            validate_nfc(&key, &format!("{}.<key>", self.path))?;
            report?;
        }
        Ok(())
    }
}

impl ser::SerializeMap for Mapping {
    type Ok = Report;
    type Error = SerializerError;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), SerializerError> {
        // Retain the original key representation/order, including invalid keys.
        self.key = Some(serde_value::to_value(key)?);
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), SerializerError> {
        self.value(value)
    }
    fn end(self) -> Result<Report, SerializerError> {
        Ok(self.finish())
    }
}
impl ser::SerializeStruct for Mapping {
    type Ok = Report;
    type Error = SerializerError;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), SerializerError> {
        self.field(key, value)
    }
    fn end(self) -> Result<Report, SerializerError> {
        Ok(self.finish())
    }
}
impl ser::SerializeStructVariant for Mapping {
    type Ok = Report;
    type Error = SerializerError;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), SerializerError> {
        self.field(key, value)
    }
    fn end(self) -> Result<Report, SerializerError> {
        Ok(self.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde::ser::{Error, SerializeMap, SerializeSeq};

    fn reference<T: Serialize + ?Sized>(value: &T) -> Report {
        let tree = serde_value::to_value(value).map_err(CanonicalJsonError::ValueSerialization)?;
        super::super::validate_serializable_value(&tree, "$")
    }
    fn same<T: Serialize + ?Sized>(value: &T) {
        match (reference(value), validate(value)) {
            (Ok(()), Ok(())) => {}
            (Err(a), Err(b)) => {
                assert_eq!(std::mem::discriminant(&a), std::mem::discriminant(&b));
                assert_eq!(a.to_string(), b.to_string());
            }
            (a, b) => panic!("validation parity differs: reference={a:?}, stream={b:?}"),
        }
    }
    struct Entries(Vec<(Value, Value)>);
    impl Serialize for Entries {
        fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(Some(self.0.len()))?;
            for (k, v) in &self.0 {
                map.serialize_entry(k, v)?;
            }
            map.end()
        }
    }
    fn key(s: &str) -> Value {
        Value::String(s.into())
    }

    #[test]
    fn sorted_keys_and_overwritten_children_preserve_the_original_refusal() {
        let invalid = Value::F64(f64::NAN);
        for entries in [
            vec![
                (key("z"), invalid.clone()),
                (key("a"), Value::U64(u64::MAX)),
            ],
            vec![(key("x"), invalid.clone()), (key("x"), Value::U8(1))],
            vec![(key("x"), Value::U8(1)), (key("x"), invalid.clone())],
            vec![
                (key("z"), invalid.clone()),
                (key("e\u{301}"), invalid.clone()),
            ],
            vec![
                (Value::Char('z'), invalid.clone()),
                (key("a"), invalid.clone()),
            ],
            vec![
                (Value::U64(0), invalid.clone()),
                (key("a"), invalid.clone()),
            ],
            vec![(Value::Option(Some(Box::new(key("a")))), invalid.clone())],
            vec![(Value::Seq(vec![key("a")]), invalid.clone())],
        ] {
            same(&Entries(entries));
        }
        assert!(
            validate(&Entries(vec![
                (key("x"), invalid),
                (key("x"), Value::U8(1))
            ]))
            .is_ok()
        );
    }

    #[test]
    fn a_later_serialization_error_still_wins_over_an_earlier_validation_failure() {
        struct Late;
        impl Serialize for Late {
            fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut seq = serializer.serialize_seq(None)?;
                seq.serialize_element(&f64::NAN)?;
                Err(S::Error::custom("late user serializer error"))
            }
        }
        same(&Late);
        assert!(matches!(
            validate(&Late),
            Err(CanonicalJsonError::ValueSerialization(_))
        ));
        struct Unsupported;
        impl Serialize for Unsupported {
            fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut seq = serializer.serialize_seq(None)?;
                seq.serialize_element(&f32::INFINITY)?;
                seq.serialize_element(&0_u128)?;
                seq.end()
            }
        }
        same(&Unsupported);
        same(&0_i128);
        same(&0_u128);
    }

    #[test]
    fn variant_key_and_nested_field_paths_match_the_reference() {
        #[derive(Serialize)]
        enum E {
            Unit,
            Scalar(f64),
            Tuple(f64, u64),
            Struct {
                z: f64,
                a: u64,
            },
            #[serde(rename = "e\u{301}")]
            BadKey(f64),
            #[serde(rename = "e\u{301}")]
            BadTuple(f64, u64),
            #[serde(rename = "e\u{301}")]
            BadStruct {
                value: f64,
            },
        }
        for value in [
            E::Unit,
            E::Scalar(f64::NAN),
            E::Tuple(f64::NAN, u64::MAX),
            E::Struct {
                z: f64::NAN,
                a: u64::MAX,
            },
            E::BadKey(f64::NAN),
            E::BadTuple(f64::NAN, 0),
            E::BadStruct { value: f64::NAN },
        ] {
            same(&Some(value));
        }
        #[derive(Serialize)]
        struct Wrapper((f64, u64));
        same(&Wrapper((f64::NAN, u64::MAX)));
        #[derive(Serialize)]
        struct Tuple(u64, f32);
        same(&Tuple(u64::MAX, f32::INFINITY));
        struct Bytes;
        impl Serialize for Bytes {
            fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_bytes(&[0, 127, 255])
            }
        }
        same(&Bytes);
    }

    #[test]
    fn nested_typed_value_matrix_matches_the_original_validation_and_canonical_bytes() {
        use super::super::{Digest, canonical_json_bytes, canonical_json_digest};
        let leaves = vec![
            Value::Unit,
            Value::Bool(true),
            Value::U8(255),
            Value::U16(1024),
            Value::U32(u32::MAX),
            Value::U64(9_007_199_254_740_991),
            Value::U64(u64::MAX),
            Value::I8(-127),
            Value::I16(-1024),
            Value::I32(i32::MIN),
            Value::I64(i64::MIN),
            Value::F32(0.3423208),
            Value::F32(f32::NAN),
            Value::F64(-0.0),
            Value::F64(f64::INFINITY),
            Value::Char('\u{344}'),
            key("café"),
            key("e\u{301}"),
            Value::Bytes(vec![0, 255]),
            Value::Option(None),
        ];
        for (i, a) in leaves.iter().enumerate() {
            for (j, b) in leaves.iter().enumerate() {
                let value = Value::Seq(vec![
                    Value::Newtype(Box::new(a.clone())),
                    Value::Map(BTreeMap::from([
                        (key("z"), b.clone()),
                        (key("a"), Value::Option(Some(Box::new(a.clone())))),
                    ])),
                ]);
                same(&value);
                let original = reference(&value).and_then(|()| {
                    serde_json_canonicalizer::to_vec(&value)
                        .map_err(CanonicalJsonError::Serialization)
                });
                match original {
                    Ok(bytes) => {
                        assert_eq!(canonical_json_bytes(&value).unwrap(), bytes, "case {i}/{j}");
                        assert_eq!(
                            canonical_json_digest(&value).unwrap(),
                            Digest::from_bytes(&bytes)
                        );
                    }
                    Err(e) => {
                        assert_eq!(
                            canonical_json_bytes(&value).unwrap_err().to_string(),
                            e.to_string()
                        );
                        assert_eq!(
                            canonical_json_digest(&value).unwrap_err().to_string(),
                            e.to_string()
                        );
                    }
                }
            }
        }
    }
}
