use crate::number::{Key, Numeric};
use crate::suite::{Check, Predicate, Rule, Stat};
use crate::{CheckResult, Table};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

fn percent(count: usize, total: usize) -> Option<f64> {
    (total != 0).then(|| count as f64 / total as f64 * 100.)
}

impl Check {
    pub(crate) fn evaluate(&self, table: &Table) -> CheckResult {
        let mut out = CheckResult::new(self.config.clone());
        let column = self.column.as_deref().and_then(|name| table.column(name));
        let observed = |n: usize| Numeric::Int(n as i128);
        match &self.rule {
            Rule::RowCount(b) => out.measure(Some(observed(table.row_count())), b),
            Rule::ColumnCount(b) => out.measure(Some(observed(table.names.len())), b),
            Rule::Ordered(expected) => {
                out.success = expected == &table.names;
                out.result = json!({"observed_value": table.names});
            }
            Rule::Exists(index) => {
                out.success = column.is_some()
                    && index.is_none_or(|i| table.names.get(i) == self.column.as_ref());
            }
            Rule::Map(predicate) => match column {
                Some(values) => {
                    evaluate_values(&mut out, predicate, self.mostly, values, table.csv)
                }
                None => out.fail("column not found"),
            },
            Rule::Aggregate(stat, bounds) => match column {
                Some(values) => match aggregate(*stat, values) {
                    Ok(n) => out.measure(n, bounds),
                    Err(msg) => out.fail(msg),
                },
                None => out.fail("column not found"),
            },
        }
        out
    }
}

fn evaluate_values(
    out: &mut CheckResult,
    predicate: &Predicate,
    mostly: f64,
    values: &[Value],
    csv: bool,
) {
    let count_nulls = matches!(predicate, Predicate::Null(_));
    let mut frequency = HashMap::new();
    if matches!(predicate, Predicate::Unique) {
        for v in values.iter().filter(|v| !v.is_null()) {
            *frequency.entry(Key::from(v)).or_insert(0usize) += 1;
        }
    }
    let mut allowed = HashSet::new();
    if let Predicate::InSet(options, _) = predicate {
        allowed.extend(options.iter().map(Key::from));
    }
    let mut samples = vec![];
    let mut missing = 0;
    let mut unexpected = 0;
    for (i, v) in values.iter().enumerate() {
        if v.is_null() && !count_nulls {
            missing += 1;
            continue;
        }
        let matches = match predicate {
            Predicate::Null(want_null) => v.is_null() == *want_null,
            Predicate::Unique => frequency[&Key::from(v)] == 1,
            Predicate::Range(b) => Numeric::from_value(v).is_some_and(|n| b.contains(n)),
            Predicate::Length(b) => v
                .as_str()
                .is_some_and(|s| b.contains(Numeric::Int(s.chars().count() as i128))),
            Predicate::Regex(re, positive) => {
                v.as_str().is_some_and(|s| re.is_match(s) == *positive)
            }
            Predicate::InSet(_, positive) => {
                let found = allowed.contains(&Key::from(v))
                    || (csv
                        && Numeric::from_value(v)
                            .is_some_and(|n| allowed.contains(&Key::from(&n.json()))));
                found == *positive
            }
        };
        if !matches {
            unexpected += 1;
            if samples.len() < 20 {
                samples.push(v);
                out.unexpected_rows.push(i + 1);
            }
        }
    }
    let total = values.len();
    let considered = total - missing;
    out.success = considered == 0 || (considered - unexpected) as f64 / considered as f64 >= mostly;
    out.result = json!({
        "element_count":total,"unexpected_count":unexpected,
        "unexpected_percent":percent(unexpected,considered),"partial_unexpected_list":samples,
    });
    if !count_nulls {
        out.result["missing_count"] = json!(missing);
        out.result["missing_percent"] = json!(percent(missing, total));
        out.result["unexpected_percent_total"] = json!(percent(unexpected, total));
        out.result["unexpected_percent_nonmissing"] = json!(percent(unexpected, considered));
    }
}

fn aggregate(stat: Stat, values: &[Value]) -> std::result::Result<Option<Numeric>, &'static str> {
    let present = values.iter().filter(|v| !v.is_null());
    if matches!(stat, Stat::Distinct | Stat::Proportion) {
        let mut keys = HashSet::new();
        let mut count = 0;
        for v in present {
            keys.insert(Key::from(v));
            count += 1;
        }
        return Ok(if matches!(stat, Stat::Distinct) {
            Some(Numeric::Int(keys.len() as i128))
        } else {
            (count != 0).then(|| Numeric::Float(keys.len() as f64 / count as f64))
        });
    }
    let mut samples = vec![];
    let (mut n, mut mean, mut m2, mut sum, mut correction) = (0usize, 0., 0., 0_f64, 0.);
    let mut extreme: Option<Numeric> = None;
    for v in present {
        let num =
            Numeric::from_value(v).ok_or("column contains a non-numeric or non-finite value")?;
        let x = num.as_float();
        n += 1;
        match stat {
            Stat::Min | Stat::Max => {
                if extreme.is_none_or(|prev| {
                    if matches!(stat, Stat::Min) {
                        num.cmp(prev).is_lt()
                    } else {
                        num.cmp(prev).is_gt()
                    }
                }) {
                    extreme = Some(num);
                }
            }
            Stat::Median => samples.push(x),
            Stat::Stdev => {
                // Welford's update avoids subtracting two large raw moments.
                let delta = x - mean;
                mean += delta / n as f64;
                m2 += delta * (x - mean);
            }
            _ => {
                // Neumaier compensated summation.
                let next = sum + x;
                correction += if sum.abs() >= x.abs() {
                    (sum - next) + x
                } else {
                    (x - next) + sum
                };
                sum = next;
            }
        }
    }
    if n == 0 || (matches!(stat, Stat::Stdev) && n < 2) {
        return Ok(None);
    }
    let result = match stat {
        Stat::Min | Stat::Max => return Ok(extreme),
        Stat::Sum => sum + correction,
        Stat::Mean => (sum + correction) / n as f64,
        Stat::Stdev => (m2 / (n - 1) as f64).sqrt(),
        Stat::Median => {
            samples.sort_unstable_by(f64::total_cmp);
            if n.is_multiple_of(2) {
                samples[n / 2 - 1].midpoint(samples[n / 2])
            } else {
                samples[n / 2]
            }
        }
        Stat::Distinct | Stat::Proportion => unreachable!(),
    };
    if !result.is_finite() {
        return Err("non-finite aggregate");
    }
    Ok(Some(Numeric::Float(result)))
}
