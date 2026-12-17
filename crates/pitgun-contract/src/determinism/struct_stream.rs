//! Opt-in digest for deterministic, derived structs with large array members.
//! JCS sorts objects by UTF-16 key, and normally buffers each encoded member.
//! For small, fixed-shape envelopes we can revisit the field list cheaply.
//! Never revisit the array elements or construct an intermediate JSON value.
use super::{
    CanonicalDigestWriter, CanonicalJsonError, Digest, Sha256, validate_canonical_serializable,
};
use serde::{
    Serialize,
    ser::{self, Error as _, Impossible},
};
use serde_json::{Error, Result};
use sha2::Digest as _;

/// Hash a repeatably serializable struct using RFC 8785, streaming its fields.
/// Each path component names an array of further derived structs. For example,
/// `&["batches"]` streams the outer struct and the structs inside its batches.
/// Final arrays are handled directly by the existing JCS writer. Missing
/// optional members are valid. Other member types use ordinary JCS.
///
/// Use only with pure derived structs (no flatten, side effects or dynamic
/// keys). Cost is quadratic in envelope field count, independent of array
/// length per field visit. The normal digest remains appropriate for maps.
pub fn canonical_struct_digest<T: Serialize>(
    value: &T,
    nested: &[&str],
) -> std::result::Result<Digest, CanonicalJsonError> {
    validate_canonical_serializable(value)?;
    let mut writer = CanonicalDigestWriter(Sha256::new());
    object(value, nested, &mut writer).map_err(CanonicalJsonError::Serialization)?;
    Ok(Digest(writer.0.finalize().into()))
}

fn object<T: Serialize + ?Sized>(
    value: &T,
    nested: &[&str],
    out: &mut CanonicalDigestWriter,
) -> Result<()> {
    let mut keys = Vec::new();
    value.serialize(Visit::Keys(&mut keys))?;
    keys.sort_unstable_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    if keys.windows(2).any(|p| p[0] == p[1]) {
        return Err(Error::custom("duplicate struct key"));
    }
    out.0.update(b"{");
    for (i, key) in keys.into_iter().enumerate() {
        if i != 0 {
            out.0.update(b",");
        }
        serde_json_canonicalizer::to_writer(&key, out)?;
        out.0.update(b":");
        value.serialize(Visit::Field {
            key,
            nested,
            out,
            seen: false,
        })?;
    }
    out.0.update(b"}");
    Ok(())
}

enum Visit<'a> {
    Keys(&'a mut Vec<&'static str>),
    Field {
        key: &'static str,
        nested: &'a [&'a str],
        out: &'a mut CanonicalDigestWriter,
        seen: bool,
    },
    Array {
        nested: &'a [&'a str],
        out: &'a mut CanonicalDigestWriter,
        first: bool,
    },
}

impl ser::SerializeStruct for Visit<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        name: &'static str,
        value: &T,
    ) -> Result<()> {
        match self {
            Visit::Keys(keys) => keys.push(name),
            Visit::Field {
                key,
                nested,
                out,
                seen,
            } if *key == name => {
                if std::mem::replace(seen, true) {
                    return Err(Error::custom("repeated struct field"));
                }
                if let Some((_, rest)) = nested.split_first().filter(|(k, _)| **k == name) {
                    value.serialize(Visit::Array {
                        nested: rest,
                        out,
                        first: true,
                    })?;
                } else {
                    serde_json_canonicalizer::to_writer(&value, *out)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn end(self) -> Result<()> {
        if matches!(self, Visit::Field { seen: false, .. }) {
            return Err(Error::custom("missing struct field"));
        }
        Ok(())
    }
}
impl ser::SerializeSeq for Visit<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        let Visit::Array { nested, out, first } = self else {
            return Err(shape());
        };
        if !std::mem::take(first) {
            out.0.update(b",");
        }
        object(value, nested, out)
    }
    fn end(self) -> Result<()> {
        let Visit::Array { out, .. } = self else {
            return Err(shape());
        };
        out.0.update(b"]");
        Ok(())
    }
}

fn shape() -> Error {
    Error::custom("expected derived struct or sequence of structs on streaming path")
}
type Unsupported = Impossible<(), Error>;
macro_rules! reject {
    ($($name:ident($($arg:ty),*) -> $ret:ty;)*) => {
        $(fn $name(self, $(_: $arg),*) -> Result<$ret> {Err(shape())})*
    };
}
impl ser::Serializer for Visit<'_> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Self;
    type SerializeStruct = Self;
    type SerializeMap = Unsupported;
    type SerializeTuple = Unsupported;
    type SerializeTupleStruct = Unsupported;
    type SerializeStructVariant = Unsupported;
    type SerializeTupleVariant = Unsupported;

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self> {
        if matches!(self, Visit::Array { .. }) {
            return Err(shape());
        }
        Ok(self)
    }
    fn serialize_seq(mut self, _: Option<usize>) -> Result<Self> {
        let Visit::Array { out, .. } = &mut self else {
            return Err(shape());
        };
        out.0.update(b"[");
        Ok(self)
    }
    reject! {
        serialize_bool(bool)->(); serialize_char(char)->(); serialize_str(&str)->();
        serialize_i8(i8)->(); serialize_i16(i16)->(); serialize_i32(i32)->(); serialize_i64(i64)->();
        serialize_u8(u8)->(); serialize_u16(u16)->(); serialize_u32(u32)->(); serialize_u64(u64)->();
        serialize_f32(f32)->(); serialize_f64(f64)->(); serialize_bytes(&[u8])->();
        serialize_unit()->(); serialize_unit_struct(&'static str)->(); serialize_none()->();
        serialize_unit_variant(&'static str,u32,&'static str)->();
        serialize_map(Option<usize>)->Unsupported; serialize_tuple(usize)->Unsupported;
        serialize_tuple_struct(&'static str,usize)->Unsupported;
        serialize_tuple_variant(&'static str,u32,&'static str,usize)->Unsupported;
        serialize_struct_variant(&'static str,u32,&'static str,usize)->Unsupported;
    }
    fn serialize_some<T: Serialize + ?Sized>(self, _: &T) -> Result<()> {
        Err(shape())
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, _: &T) -> Result<()> {
        Err(shape())
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<()> {
        Err(shape())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical_json_digest;
    #[derive(Serialize)]
    struct Batch {
        #[serde(rename = "\u{e000}")]
        tail: &'static str,
        #[serde(rename = "\u{10000}")]
        samples: Vec<f64>,
    }
    #[derive(Serialize)]
    struct ResultSet {
        z: u32,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        batches: Vec<Batch>,
        #[serde(rename = "a\"b")]
        a: bool,
    }
    #[test]
    fn matches_ordinary_digest_and_validation_paths() {
        for n in [0, 1, 3, 50] {
            let mut result = ResultSet {
                z: 42,
                batches: (0..n)
                    .map(|i| Batch {
                        tail: "\n𝄞",
                        samples: vec![-0.0, 1e-12, 1e23, i as f64],
                    })
                    .collect(),
                a: false,
            };
            assert_eq!(
                canonical_struct_digest(&result, &["batches"]).unwrap(),
                canonical_json_digest(&result).unwrap()
            );
            if n > 0 {
                result.batches[n - 1].samples.push(f64::NAN);
                assert_eq!(
                    canonical_struct_digest(&result, &["batches"])
                        .unwrap_err()
                        .to_string(),
                    canonical_json_digest(&result).unwrap_err().to_string()
                );
            }
        }
    }
    #[test]
    fn wrong_shapes_are_refused() {
        assert!(canonical_struct_digest(&vec![1, 2], &[]).is_err());
        let data = ResultSet {
            z: 42,
            batches: vec![],
            a: true,
        };
        assert!(canonical_struct_digest(&data, &["z"]).is_err());
    }
}
