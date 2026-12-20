use crate::{Error, Report, Result, Table, number::Numeric};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A reusable, checked suite. An unknown rule or option is an error, never a skipped test.
#[derive(Debug)]
pub struct Suite {
    pub(crate) name: String,
    pub(crate) checks: Vec<Check>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    name: String,
    expectations: Vec<Expectation>,
    #[serde(default)]
    suite_parameters: Option<Map<String, Value>>,
    #[serde(default, rename = "id")]
    _id: Option<String>,
    #[serde(default, rename = "notes")]
    _notes: Value,
    #[serde(default, rename = "meta")]
    _meta: Value,
    #[serde(default, rename = "description")]
    _description: Value,
}

fn empty_meta() -> Value {
    json!({})
}
fn critical() -> String {
    "critical".into()
}

/// A serialized GX 1.x expectation, retained in the corresponding result.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expectation {
    /// GX's snake_case expectation type.
    #[serde(rename = "type")]
    pub kind: String,
    /// Literal keyword arguments.
    #[serde(default)]
    pub kwargs: Map<String, Value>,
    /// User metadata.
    #[serde(default = "empty_meta")]
    pub meta: Value,
    /// Advisory GX severity. Every failed check affects the overall outcome.
    #[serde(default = "critical")]
    pub severity: String,
    /// Optional GX identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Optional notes.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub notes: Value,
    /// Optional display description.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub description: Value,
}

#[derive(Debug)]
pub(crate) struct Check {
    pub config: Expectation,
    pub column: Option<String>,
    pub rule: Rule,
    pub mostly: f64,
}

#[derive(Debug)]
pub(crate) enum Rule {
    RowCount(Bounds),
    ColumnCount(Bounds),
    Ordered(Vec<String>),
    Exists(Option<usize>),
    Map(Predicate),
    Aggregate(Stat, Bounds),
}

#[derive(Debug)]
pub(crate) enum Predicate {
    Null(bool),
    Unique,
    Range(Bounds),
    Length(Bounds),
    Regex(Regex, bool),
    InSet(Vec<Value>, bool),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Stat {
    Min,
    Max,
    Mean,
    Median,
    Sum,
    Stdev,
    Distinct,
    Proportion,
}

#[derive(Debug)]
pub(crate) struct Bounds {
    min: Option<Numeric>,
    max: Option<Numeric>,
    strict_min: bool,
    strict_max: bool,
}

impl Bounds {
    pub fn contains(&self, n: Numeric) -> bool {
        self.min.is_none_or(|m| {
            if self.strict_min {
                n.cmp(m).is_gt()
            } else {
                n.cmp(m).is_ge()
            }
        }) && self.max.is_none_or(|m| {
            if self.strict_max {
                n.cmp(m).is_lt()
            } else {
                n.cmp(m).is_le()
            }
        })
    }

    fn equal(args: &mut Args) -> Result<Self> {
        let n = args
            .count("value")?
            .ok_or_else(|| Error::Suite("missing value".into()))?;
        let n = Numeric::Int(n as i128);
        Ok(Self {
            min: Some(n),
            max: Some(n),
            strict_min: false,
            strict_max: false,
        })
    }

    fn range(args: &mut Args) -> Result<Self> {
        let min = args.number("min_value")?;
        let max = args.number("max_value")?;
        let strict_min = args.take("strict_min")?.unwrap_or(false);
        let strict_max = args.take("strict_max")?.unwrap_or(false);
        if min.is_none() && max.is_none() {
            return Err(Error::Suite("provide min_value or max_value".into()));
        }
        if let (Some(a), Some(b)) = (min, max)
            && (a.cmp(b).is_gt() || (a.cmp(b).is_eq() && (strict_min || strict_max)))
        {
            return Err(Error::Suite("empty or inverted bounds".into()));
        }
        Ok(Self {
            min,
            max,
            strict_min,
            strict_max,
        })
    }
}

// Consume only arguments implemented for this rule. Anything left over is an error.
struct Args(Map<String, Value>);

impl Args {
    fn take<T: serde::de::DeserializeOwned>(&mut self, key: &str) -> Result<Option<T>> {
        self.0
            .remove(key)
            .map(|v| {
                serde_json::from_value(v).map_err(|e| Error::Suite(format!("invalid {key}: {e}")))
            })
            .transpose()
    }
    fn require<T: serde::de::DeserializeOwned>(&mut self, key: &str) -> Result<T> {
        self.take(key)?
            .ok_or_else(|| Error::Suite(format!("missing {key}")))
    }
    fn number(&mut self, key: &str) -> Result<Option<Numeric>> {
        match self.0.remove(key) {
            Some(Value::Number(n)) => Ok(Numeric::from_value(&Value::Number(n))),
            None | Some(Value::Null) => Ok(None),
            _ => Err(Error::Suite(format!("{key} must be a finite JSON number"))),
        }
    }
    fn count(&mut self, key: &str) -> Result<Option<usize>> {
        match self.number(key)? {
            Some(Numeric::Int(n)) if usize::try_from(n).is_ok() => Ok(Some(n as usize)),
            None => Ok(None),
            _ => Err(Error::Suite(format!("{key} must be a nonnegative integer"))),
        }
    }
}

impl Check {
    fn compile(config: Expectation) -> Result<Self> {
        use Predicate::*;
        use Rule::*;
        use Stat::*;
        let kind = config.kind.as_str();
        let mut args = Args(config.kwargs.clone());
        let column = if kind.starts_with("expect_column_") {
            let name: String = args.require("column")?;
            if name.trim().is_empty() {
                return Err(Error::Suite("empty column name".into()));
            }
            Some(name)
        } else {
            None
        };
        let rule = match kind {
            "expect_table_row_count_to_equal" => RowCount(Bounds::equal(&mut args)?),
            "expect_table_row_count_to_be_between" => RowCount(Bounds::range(&mut args)?),
            "expect_table_column_count_to_equal" => ColumnCount(Bounds::equal(&mut args)?),
            "expect_table_column_count_to_be_between" => ColumnCount(Bounds::range(&mut args)?),
            "expect_table_columns_to_match_ordered_list" => Ordered(args.require("column_list")?),
            "expect_column_to_exist" => Exists(args.count("column_index")?),
            "expect_column_values_to_not_be_null" => Map(Null(false)),
            "expect_column_values_to_be_null" => Map(Null(true)),
            "expect_column_values_to_be_unique" => Map(Unique),
            "expect_column_values_to_be_between" => Map(Range(Bounds::range(&mut args)?)),
            "expect_column_value_lengths_to_equal" => Map(Length(Bounds::equal(&mut args)?)),
            "expect_column_value_lengths_to_be_between" => Map(Length(Bounds::range(&mut args)?)),
            "expect_column_values_to_match_regex" | "expect_column_values_to_not_match_regex" => {
                let pattern: String = args.require("regex")?;
                let regex = regex::Regex::new(&pattern).map_err(|e| Error::Suite(e.to_string()))?;
                Map(Regex(regex, !kind.contains("_not_")))
            }
            "expect_column_values_to_be_in_set" | "expect_column_values_to_not_be_in_set" => {
                let values: Vec<Value> = args.require("value_set")?;
                if values.iter().any(|v| v.is_array() || v.is_object()) {
                    return Err(Error::Suite("expected scalar value_set entries".into()));
                }
                Map(InSet(values, !kind.contains("_not_")))
            }
            "expect_column_min_to_be_between" => Aggregate(Min, Bounds::range(&mut args)?),
            "expect_column_max_to_be_between" => Aggregate(Max, Bounds::range(&mut args)?),
            "expect_column_mean_to_be_between" => Aggregate(Mean, Bounds::range(&mut args)?),
            "expect_column_median_to_be_between" => Aggregate(Median, Bounds::range(&mut args)?),
            "expect_column_sum_to_be_between" => Aggregate(Sum, Bounds::range(&mut args)?),
            "expect_column_stdev_to_be_between" => Aggregate(Stdev, Bounds::range(&mut args)?),
            "expect_column_unique_value_count_to_be_between" => {
                Aggregate(Distinct, Bounds::range(&mut args)?)
            }
            "expect_column_proportion_of_unique_values_to_be_between" => {
                Aggregate(Proportion, Bounds::range(&mut args)?)
            }
            _ => return Err(Error::Suite(format!("unsupported expectation {kind:?}"))),
        };
        let mostly = if matches!(rule, Map(_)) {
            args.take("mostly")?.unwrap_or(1.0)
        } else {
            1.0
        };
        if !(0.0..=1.0).contains(&mostly) {
            return Err(Error::Suite("mostly must be in [0, 1]".into()));
        }
        if let Some(key) = args.0.keys().next() {
            return Err(Error::Suite(format!(
                "unsupported option {key:?} for {kind}"
            )));
        }
        Ok(Self {
            config,
            column,
            rule,
            mostly,
        })
    }
}

impl Suite {
    /// Compile GX Core 1.x suite JSON. Unsupported options fail before validation.
    pub fn from_json(text: &str) -> Result<Self> {
        let doc: Document = serde_json::from_str(text)?;
        if doc.suite_parameters.is_some_and(|p| !p.is_empty()) {
            return Err(Error::Suite("suite parameters are not supported".into()));
        }
        Self::compile(doc.name, doc.expectations)
    }

    pub(crate) fn compile(name: String, configs: Vec<Expectation>) -> Result<Self> {
        if name.trim().is_empty() || configs.is_empty() {
            return Err(Error::Suite(
                "a suite needs a name and at least one expectation".into(),
            ));
        }
        let checks = configs
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                Check::compile(c).map_err(|e| Error::Suite(format!("expectation {}: {e}", i + 1)))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { name, checks })
    }

    /// Validate every check. A failed expectation is a report, not a parsing error.
    pub fn validate(&self, table: &Table) -> Report {
        Report::evaluate(self, table)
    }

    /// Return a normalized JSON suite for reuse.
    pub fn to_json(&self) -> Result<String> {
        let expectations: Vec<_> = self.checks.iter().map(|c| &c.config).collect();
        Ok(serde_json::to_string_pretty(
            &json!({"name":self.name, "expectations":expectations}),
        )?)
    }
}
