use crate::{Error, Expectation, Report, Result, Suite, Table};
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;

/// Fluent builder. Use [Suite::from_json] to run a saved suite.
#[must_use]
pub struct Validator {
    table: Table,
    configs: Vec<Expectation>,
    problem: Option<String>,
}

impl Validator {
    /// Start a set of checks on an in-memory table.
    pub fn new(table: Table) -> Self {
        Self {
            table,
            configs: vec![],
            problem: None,
        }
    }

    /// Start with a file in any enabled format.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self::new(Table::open(path)?))
    }

    /// Start with a CSV file, irrespective of the extension.
    pub fn from_csv(path: impl AsRef<Path>) -> Result<Self> {
        Self::read_csv(std::fs::File::open(path)?)
    }

    /// Start with any CSV reader.
    pub fn read_csv(input: impl Read) -> Result<Self> {
        Ok(Self::new(Table::read_csv(input)?))
    }

    fn push(mut self, kind: &str, kwargs: Value) -> Self {
        self.configs.push(Expectation {
            kind: kind.into(),
            kwargs: kwargs.as_object().unwrap().clone(),
            meta: json!({}),
            severity: "critical".into(),
            id: None,
            notes: Value::Null,
            description: Value::Null,
        });
        self
    }

    /// Add any supported GX rule via its exact type and literal JSON kwargs.
    pub fn expect(mut self, kind: &str, kwargs: Value) -> Self {
        if !kwargs.is_object() {
            self.problem = Some("expectation kwargs must be an object".into());
            return self;
        }
        self.push(kind, kwargs)
    }

    /// Require the column to be present.
    pub fn expect_column(self, column: &str) -> Self {
        self.push("expect_column_to_exist", json!({"column":column}))
    }
    /// Require a non-null value on each record.
    pub fn expect_not_null(self, column: &str) -> Self {
        self.push(
            "expect_column_values_to_not_be_null",
            json!({"column":column}),
        )
    }
    /// Count all occurrences of repeated non-null values.
    pub fn expect_unique(self, column: &str) -> Self {
        self.push(
            "expect_column_values_to_be_unique",
            json!({"column":column}),
        )
    }
    /// Inclusive numeric range. Combine with expect_not_null to require a value.
    pub fn expect_between(
        mut self,
        column: &str,
        min: impl Into<Value>,
        max: impl Into<Value>,
    ) -> Self {
        let (min, max) = (min.into(), max.into());
        if !min.is_number() || !max.is_number() {
            self.problem = Some("bounds must be finite numbers".into());
        }
        self.push(
            "expect_column_values_to_be_between",
            json!({"column":column,"min_value":min,"max_value":max}),
        )
    }
    /// Require strictly positive non-null numbers.
    pub fn expect_positive(self, column: &str) -> Self {
        self.push(
            "expect_column_values_to_be_between",
            json!({"column":column,"min_value":0,"strict_min":true}),
        )
    }
    /// Search each non-null string using Rust regex syntax.
    pub fn expect_regex(self, column: &str, regex: &str) -> Self {
        self.push(
            "expect_column_values_to_match_regex",
            json!({"column":column,"regex":regex}),
        )
    }
    /// Require membership in an allowed set.
    pub fn expect_in_set<T: Into<Value>>(
        self,
        column: &str,
        values: impl IntoIterator<Item = T>,
    ) -> Self {
        let values: Vec<Value> = values.into_iter().map(Into::into).collect();
        self.push(
            "expect_column_values_to_be_in_set",
            json!({"column":column,"value_set":values}),
        )
    }
    /// Require an exact record count.
    pub fn expect_row_count(self, n: usize) -> Self {
        self.push("expect_table_row_count_to_equal", json!({"value":n}))
    }
    /// Set the minimum fraction that must pass the immediately preceding row-wise check.
    pub fn mostly(mut self, fraction: f64) -> Self {
        match self.configs.last_mut() {
            Some(config) => {
                config.kwargs.insert("mostly".into(), json!(fraction));
            }
            None => self.problem = Some("mostly must follow a row-wise expectation".into()),
        }
        self
    }
    /// Compile these rules for reuse on other tables.
    pub fn suite(&self, name: &str) -> Result<Suite> {
        if let Some(msg) = &self.problem {
            return Err(Error::Suite(msg.clone()));
        }
        Suite::compile(name.into(), self.configs.clone())
    }
    /// Evaluate rules in the order they were supplied.
    pub fn validate(&self) -> Result<Report> {
        Ok(self.suite("validation")?.validate(&self.table))
    }
}
