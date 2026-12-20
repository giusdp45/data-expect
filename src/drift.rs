use crate::{Error, Result, Table, number::Numeric};
use serde::Serialize;

/// Two-sample Kolmogorov–Smirnov distance on non-null numeric values.
#[derive(Debug, Clone, Serialize)]
pub struct Drift {
    /// Largest absolute separation between the two cumulative distributions.
    pub distance: f64,
    /// Number of non-null baseline values.
    pub reference_count: usize,
    /// Number of non-null current values.
    pub current_count: usize,
}

impl Table {
    /// Compare this column to a baseline. The distance ranges from 0 to 1.
    pub fn drift(&self, reference: &Self, column: &str) -> Result<Drift> {
        let sorted = |t: &Table| -> Result<Vec<Numeric>> {
            let mut numbers = t
                .column(column)
                .ok_or_else(|| Error::Input(format!("unknown column {column:?}")))?
                .iter()
                .filter(|v| !v.is_null())
                .map(|v| {
                    Numeric::from_value(v)
                        .ok_or_else(|| Error::Input(format!("non-numeric value in {column:?}")))
                })
                .collect::<Result<Vec<_>>>()?;
            if numbers.is_empty() {
                return Err(Error::Input(format!("no observations for {column:?}")));
            }
            numbers.sort_unstable_by(|a, b| a.cmp(*b));
            Ok(numbers)
        };
        let a = sorted(reference)?;
        let b = sorted(self)?;
        let (mut i, mut j, mut distance) = (0, 0, 0_f64);
        while i < a.len() && j < b.len() {
            let next = if a[i].cmp(b[j]).is_le() { a[i] } else { b[j] };
            // Advance both ECDFs across ties before measuring the gap.
            while i < a.len() && a[i].cmp(next).is_eq() {
                i += 1;
            }
            while j < b.len() && b[j].cmp(next).is_eq() {
                j += 1;
            }
            distance = distance.max((i as f64 / a.len() as f64 - j as f64 / b.len() as f64).abs());
        }
        Ok(Drift {
            distance,
            reference_count: a.len(),
            current_count: b.len(),
        })
    }
}
