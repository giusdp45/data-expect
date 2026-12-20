use serde_json::{Number, Value};
use std::cmp::Ordering;

// Keep integer identifiers and integer bounds exact, even beyond f64's 53-bit precision.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Numeric {
    Int(i128),
    Float(f64),
}

impl Numeric {
    pub fn from_value(v: &Value) -> Option<Self> {
        if let Some(n) = v.as_i64() {
            return Some(Self::Int(n.into()));
        }
        if let Some(n) = v.as_u64() {
            return Some(Self::Int(n.into()));
        }
        if let Some(n) = v.as_f64() {
            return Self::float(n);
        }
        let text = v.as_str()?.trim();
        if let Ok(n) = text.parse::<i64>() {
            return Some(Self::Int(n.into()));
        }
        if let Ok(n) = text.parse::<u64>() {
            return Some(Self::Int(n.into()));
        }
        Self::float(text.parse().ok()?)
    }

    fn float(n: f64) -> Option<Self> {
        if !n.is_finite() {
            return None;
        }
        if n.fract() == 0. && n >= i64::MIN as f64 && n < 18446744073709551616. {
            return Some(Self::Int(n as i128));
        }
        Some(Self::Float(n))
    }

    pub fn as_float(self) -> f64 {
        match self {
            Self::Int(n) => n as f64,
            Self::Float(n) => n,
        }
    }

    pub fn cmp(self, other: Self) -> Ordering {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a.cmp(&b),
            _ => self.as_float().total_cmp(&other.as_float()),
        }
    }

    pub fn json(self) -> Value {
        match self {
            Self::Int(n) => Value::Number(Number::from_i128(n).expect("normalized 64-bit integer")),
            Self::Float(f) => Value::from(f),
        }
    }
}

#[derive(Hash, Eq, PartialEq)]
pub(crate) enum Key<'a> {
    Text(&'a str),
    Integer(i128),
    Float(u64),
    Boolean(bool),
    Null,
}

impl<'a> From<&'a Value> for Key<'a> {
    fn from(value: &'a Value) -> Self {
        match value {
            Value::String(s) => Self::Text(s),
            Value::Bool(v) => Self::Boolean(*v),
            Value::Number(_) => {
                match Numeric::from_value(value).expect("JSON numbers are finite") {
                    Numeric::Int(n) => Self::Integer(n),
                    Numeric::Float(n) => Self::Float(n.to_bits()),
                }
            }
            _ => Self::Null,
        }
    }
}
