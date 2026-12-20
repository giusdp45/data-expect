use crate::{Error, Result, Table};
use serde_json::Value;

fn finite(v: f64) -> Result<Value> {
    if !v.is_finite() {
        return Err(Error::Input("non-finite floating point cell".into()));
    }
    Ok(v.into())
}

#[cfg(feature = "arrow")]
impl Table {
    /// Copy an Apache Arrow record batch of primitive scalar columns.
    pub fn from_arrow(batch: &arrow_array::RecordBatch) -> Result<Self> {
        let mut table = Self::empty(
            batch
                .schema()
                .fields()
                .iter()
                .map(|f| f.name().clone())
                .collect(),
        )?;
        table.append_batch(batch)?;
        Ok(table)
    }

    fn append_batch(&mut self, batch: &arrow_array::RecordBatch) -> Result<()> {
        use arrow_array::*;
        use arrow_schema::DataType;
        for (i, array) in batch.columns().iter().enumerate() {
            macro_rules! read {
                ($ty:ty, $convert:expr) => {{
                    let typed = array.as_any().downcast_ref::<$ty>().ok_or_else(|| {
                        Error::Input(format!("invalid Arrow array for column {}", self.names[i]))
                    })?;
                    typed
                        .iter()
                        .map(|cell| match cell {
                            Some(v) => ($convert)(v),
                            None => Ok(Value::Null),
                        })
                        .collect::<Result<Vec<_>>>()?
                }};
                ($ty:ty) => {
                    read!($ty, |v| Ok(Value::from(v)))
                };
            }
            let values = match array.data_type() {
                DataType::Null => vec![Value::Null; array.len()],
                DataType::Boolean => read!(BooleanArray),
                DataType::Utf8 => read!(StringArray),
                DataType::Utf8View => read!(StringViewArray),
                DataType::LargeUtf8 => read!(LargeStringArray),
                DataType::Int8 => read!(Int8Array),
                DataType::Int16 => read!(Int16Array),
                DataType::Int32 => read!(Int32Array),
                DataType::Int64 => read!(Int64Array),
                DataType::UInt8 => read!(UInt8Array),
                DataType::UInt16 => read!(UInt16Array),
                DataType::UInt32 => read!(UInt32Array),
                DataType::UInt64 => read!(UInt64Array),
                DataType::Float32 => read!(Float32Array, |v| finite(f64::from(v))),
                DataType::Float64 => read!(Float64Array, finite),
                ty => {
                    return Err(Error::Input(format!(
                        "unsupported Arrow type {ty} for column {}",
                        self.names[i]
                    )));
                }
            };
            self.append_column(i, values);
        }
        Ok(())
    }

    /// Read all batches from an uncompressed or Snappy-compressed Parquet file.
    #[cfg(feature = "parquet")]
    pub fn read_parquet(file: std::fs::File) -> Result<Self> {
        use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
        let error = |e: parquet::errors::ParquetError| Error::Input(format!("Parquet: {e}"));
        let builder = ParquetRecordBatchReaderBuilder::try_new(file).map_err(error)?;
        let mut table = Self::empty(
            builder
                .schema()
                .fields()
                .iter()
                .map(|f| f.name().clone())
                .collect(),
        )?;
        for batch in builder.build().map_err(error)? {
            table.append_batch(&batch.map_err(|e| Error::Input(e.to_string()))?)?;
        }
        Ok(table)
    }
}

#[cfg(feature = "polars")]
impl Table {
    /// Copy primitive columns from a Polars DataFrame, preserving nulls and column order.
    pub fn from_polars(frame: &polars_core::prelude::DataFrame) -> Result<Self> {
        use polars_core::prelude::AnyValue::*;
        let mut cols = vec![];
        for column in frame.columns() {
            let mut values = Vec::with_capacity(frame.height());
            for i in 0..frame.height() {
                let v = column.get(i).map_err(|e| Error::Input(e.to_string()))?;
                values.push(match v {
                    Null => Value::Null,
                    Boolean(v) => v.into(),
                    String(v) => v.into(),
                    StringOwned(v) => v.as_str().into(),
                    Int8(v) => v.into(),
                    Int16(v) => v.into(),
                    Int32(v) => v.into(),
                    Int64(v) => v.into(),
                    UInt8(v) => v.into(),
                    UInt16(v) => v.into(),
                    UInt32(v) => v.into(),
                    UInt64(v) => v.into(),
                    Float32(v) => finite(v.into())?,
                    Float64(v) => finite(v)?,
                    _ => {
                        return Err(Error::Input(format!(
                            "unsupported Polars type {} for column {}",
                            column.dtype(),
                            column.name()
                        )));
                    }
                });
            }
            cols.push((column.name().to_string(), values));
        }
        Self::from_columns(cols)
    }
}
