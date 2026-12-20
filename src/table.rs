use crate::{Error, Result};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

/// An in-memory table of named scalar columns. Column order and row order are stable.
#[derive(Clone, Debug)]
pub struct Table {
    pub(crate) names: Vec<String>,
    columns: Vec<Vec<Value>>,
    // CSV cells remain text so that identifiers like 001 and 1 stay distinct.
    pub(crate) csv: bool,
}

impl Table {
    /// Build a table from equally sized columns of JSON scalars.
    pub fn from_columns(columns: Vec<(String, Vec<Value>)>) -> Result<Self> {
        let (names, columns): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
        let mut table = Self::empty(names)?;
        let len = columns[0].len();
        for (name, values) in table.names.iter().zip(&columns) {
            if values.len() != len {
                return Err(Error::Input(format!(
                    "column {name:?} has a different length"
                )));
            }
            if values.iter().any(|v| v.is_array() || v.is_object()) {
                return Err(Error::Input(format!("nested values in column {name:?}")));
            }
        }
        table.columns = columns;
        Ok(table)
    }

    pub(crate) fn empty(names: Vec<String>) -> Result<Self> {
        if names.is_empty() {
            return Err(Error::Input("expected at least one column".into()));
        }
        let mut seen = HashSet::new();
        for name in &names {
            if name.trim().is_empty() || !seen.insert(name) {
                return Err(Error::Input(format!(
                    "blank or duplicate column name {name:?}"
                )));
            }
        }
        Ok(Self {
            columns: vec![vec![]; names.len()],
            names,
            csv: false,
        })
    }

    /// Read CSV with a mandatory header. Empty cells are null. Other cells keep their spelling.
    pub fn read_csv(input: impl Read) -> Result<Self> {
        let mut reader = csv::Reader::from_reader(input);
        let mut table = Self::empty(reader.headers()?.iter().map(str::to_owned).collect())?;
        table.csv = true;
        let mut record = csv::StringRecord::new();
        while reader.read_record(&mut record)? {
            for (col, text) in table.columns.iter_mut().zip(&record) {
                col.push(if text.is_empty() {
                    Value::Null
                } else {
                    Value::from(text)
                });
            }
        }
        Ok(table)
    }

    /// Read a JSON array of flat objects. Absent keys become null.
    pub fn read_json(input: impl Read) -> Result<Self> {
        let rows: Vec<Row> = serde_json::from_reader(input)?;
        Self::from_rows(rows.into_iter().map(Ok))
    }

    /// Read one JSON object per line, skipping blank lines.
    pub fn read_json_lines(input: impl Read) -> Result<Self> {
        let rows = BufReader::new(input)
            .lines()
            .enumerate()
            .filter(|(_, line)| !matches!(line, Ok(s) if s.trim().is_empty()))
            .map(|(i, line)| {
                serde_json::from_str(&line?)
                    .map_err(|e| Error::Input(format!("JSON line {}: {e}", i + 1)))
            });
        Self::from_rows(rows)
    }

    fn from_rows(rows: impl Iterator<Item = Result<Row>>) -> Result<Self> {
        let mut columns: Vec<(String, Vec<Value>)> = vec![];
        let mut indices = HashMap::new();
        for (index, row) in rows.enumerate() {
            for (name, value) in row?.0 {
                let pos = *indices.entry(name.clone()).or_insert_with(|| {
                    columns.push((name, vec![Value::Null; index]));
                    columns.len() - 1
                });
                columns[pos].1.push(value);
            }
            for (_, column) in &mut columns {
                if column.len() <= index {
                    column.push(Value::Null);
                }
            }
        }
        Self::from_columns(columns)
    }

    /// Select a reader by extension (.csv, .json, .jsonl, .ndjson or .parquet).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let file = File::open(path)?;
        match path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "csv" => Self::read_csv(file),
            "json" => Self::read_json(BufReader::new(file)),
            "ndjson" | "jsonl" => Self::read_json_lines(file),
            #[cfg(feature = "parquet")]
            "parquet" => Self::read_parquet(file),
            #[cfg(not(feature = "parquet"))]
            "parquet" => Err(Error::Input(
                "rebuild with --features parquet to read Parquet".into(),
            )),
            _ => Err(Error::Input(format!(
                "unknown data format for {}",
                path.display()
            ))),
        }
    }

    /// Number of records, excluding any header.
    pub fn row_count(&self) -> usize {
        self.columns[0].len()
    }

    /// Names in source order.
    pub fn column_names(&self) -> &[String] {
        &self.names
    }

    /// Look up a column using a case-sensitive name.
    pub fn column(&self, name: &str) -> Option<&[Value]> {
        self.names
            .iter()
            .position(|n| n == name)
            .map(|i| self.columns[i].as_slice())
    }

    #[cfg(feature = "arrow")]
    pub(crate) fn append_column(&mut self, i: usize, values: Vec<Value>) {
        self.columns[i].extend(values);
    }
}

// Read keys in source order, rejecting ambiguous rows before a map can overwrite duplicates.
struct Row(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct RowVisitor;
        impl<'de> Visitor<'de> for RowVisitor {
            type Value = Row;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a flat object with unique column names")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Row, A::Error> {
                let mut entries = vec![];
                let mut seen = HashSet::new();
                while let Some((name, value)) = map.next_entry::<String, Value>()? {
                    if !seen.insert(name.clone()) {
                        return Err(serde::de::Error::custom(format!("duplicate key {name:?}")));
                    }
                    entries.push((name, value));
                }
                Ok(Row(entries))
            }
        }
        d.deserialize_map(RowVisitor)
    }
}
