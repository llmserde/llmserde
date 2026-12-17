//! Validate duplicate names and interoperable numbers before materializing maps.
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::{collections::HashSet, fmt};

pub(super) struct Checked<const NUMERIC_VISITS: bool = true>;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

impl<'de, const NUMERIC_VISITS: bool> Deserialize<'de> for Checked<NUMERIC_VISITS> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(CheckVisitor::<NUMERIC_VISITS>)
    }
}
struct CheckVisitor<const NUMERIC_VISITS: bool>;
impl<'de, const NUMERIC_VISITS: bool> Visitor<'de> for CheckVisitor<NUMERIC_VISITS> {
    type Value = Checked<NUMERIC_VISITS>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an interoperable JSON value")
    }
    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Checked<NUMERIC_VISITS>, E> {
        Ok(Checked)
    }
    fn visit_unit<E: de::Error>(self) -> Result<Checked<NUMERIC_VISITS>, E> {
        Ok(Checked)
    }
    fn visit_str<E: de::Error>(self, _: &str) -> Result<Checked<NUMERIC_VISITS>, E> {
        Ok(Checked)
    }
    fn visit_i64<E: de::Error>(self, n: i64) -> Result<Checked<NUMERIC_VISITS>, E> {
        self.visit_u64(n.unsigned_abs())
    }
    fn visit_u64<E: de::Error>(self, n: u64) -> Result<Checked<NUMERIC_VISITS>, E> {
        self.visit_u128(u128::from(n))
    }
    fn visit_i128<E: de::Error>(self, n: i128) -> Result<Checked<NUMERIC_VISITS>, E> {
        self.visit_u128(n.unsigned_abs())
    }
    fn visit_u128<E: de::Error>(self, n: u128) -> Result<Checked<NUMERIC_VISITS>, E> {
        if NUMERIC_VISITS && n > u128::from(MAX_SAFE_INTEGER) {
            Err(E::custom("llmserde:unsafe_integer"))
        } else {
            Ok(Checked)
        }
    }
    fn visit_f64<E: de::Error>(self, n: f64) -> Result<Checked<NUMERIC_VISITS>, E> {
        if NUMERIC_VISITS && !n.is_finite() {
            return Err(E::custom("llmserde:non_finite_number"));
        }
        if NUMERIC_VISITS && n.abs() > MAX_SAFE_INTEGER as f64 && n.fract() == 0.0 {
            return Err(E::custom("llmserde:unsafe_integer"));
        }
        Ok(Checked)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Checked<NUMERIC_VISITS>, A::Error> {
        while a.next_element::<Checked<NUMERIC_VISITS>>()?.is_some() {}
        Ok(Checked)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Checked<NUMERIC_VISITS>, A::Error> {
        let mut names = HashSet::new();
        while let Some(name) = a.next_key::<String>()? {
            if !names.insert(name) {
                return Err(de::Error::custom("llmserde:duplicate_key"));
            }
            a.next_value::<Checked<NUMERIC_VISITS>>()?;
        }
        Ok(Checked)
    }
}

pub(super) fn rejection(message: &str) -> Option<crate::SanitizeError> {
    if message.starts_with("number out of range") {
        return Some(crate::SanitizeError::ValuePolicy {
            code: "number_out_of_range",
        });
    }
    ["duplicate_key", "unsafe_integer", "non_finite_number"]
        .into_iter()
        .find(|code| message.starts_with(&format!("llmserde:{code}")))
        .map(|code| crate::SanitizeError::ValuePolicy { code })
}

/// Check original numeric tokens after strict JSON syntax validation. Serde's
/// arbitrary_precision feature can route numbers through synthetic map/string
/// visits, so numeric Visitor methods alone are not a policy boundary.
/// This scan ignores quoted keys/values and allocates no token buffers.
pub(super) fn check_json_numbers(json: &str) -> Result<(), crate::SanitizeError> {
    let bytes = json.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() {
                    match bytes[i] {
                        b'\\' => i += 2,
                        b'"' => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = i;
                while i < bytes.len()
                    && matches!(bytes[i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                {
                    i += 1;
                }
                let number = json[start..i].parse::<f64>().map_err(|_| {
                    crate::SanitizeError::ValuePolicy {
                        code: "number_out_of_range",
                    }
                })?;
                if !number.is_finite() {
                    return Err(crate::SanitizeError::ValuePolicy {
                        code: "number_out_of_range",
                    });
                }
                if number.abs() > MAX_SAFE_INTEGER as f64 && number.fract() == 0.0 {
                    return Err(crate::SanitizeError::ValuePolicy {
                        code: "unsafe_integer",
                    });
                }
            }
            _ => i += 1,
        }
    }
    Ok(())
}
