use data_expect::{Table, Validator};

#[cfg(feature = "arrow")]
fn batch() -> arrow_array::RecordBatch {
    use arrow_array::{ArrayRef, Int64Array, RecordBatch, StringArray};
    use std::sync::Arc;
    RecordBatch::try_from_iter([
        ("id", Arc::new(Int64Array::from(vec![1, 2, 3])) as ArrayRef),
        (
            "name",
            Arc::new(StringArray::from(vec![Some("a"), None, Some("c")])) as ArrayRef,
        ),
    ])
    .unwrap()
}

#[cfg(feature = "arrow")]
#[test]
fn arrow_preserves_nulls_and_types() {
    use arrow_array::{ArrayRef, Float64Array, RecordBatch};
    use std::sync::Arc;
    let t = Table::from_arrow(&batch()).unwrap();
    assert_eq!(t.column_names(), ["id", "name"]);
    assert_eq!(t.column("id").unwrap()[0], 1);
    let r = Validator::new(t)
        .expect_unique("id")
        .expect_not_null("name")
        .validate()
        .unwrap();
    assert!(r.results[0].success);
    assert_eq!(r.results[1].unexpected_rows, [2]);
    let nan = RecordBatch::try_from_iter([(
        "x",
        Arc::new(Float64Array::from(vec![f64::NAN])) as ArrayRef,
    )])
    .unwrap();
    assert!(Table::from_arrow(&nan).is_err());
}

#[cfg(feature = "polars")]
#[test]
fn polars_frame_validation() {
    let df =
        polars_core::df!("id" => [1i64,2,2], "name" => [Some("Lee"),None,Some("Sam")]).unwrap();
    let t = Table::from_polars(&df).unwrap();
    let r = Validator::new(t)
        .expect_unique("id")
        .expect_not_null("name")
        .validate()
        .unwrap();
    assert_eq!(r.results[0].unexpected_rows, [2, 3]);
    assert_eq!(r.results[1].unexpected_rows, [2]);
}

#[cfg(feature = "parquet")]
#[test]
fn parquet_snappy_checks_duplicates_across_batches() {
    use parquet::{arrow::ArrowWriter, basic::Compression, file::properties::WriterProperties};
    use std::fs::{File, remove_file};
    let path = std::env::temp_dir().join(format!(
        "data-expect-{}-{}.parquet",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let props = WriterProperties::builder()
        .set_compression(Compression::SNAPPY)
        .build();
    let batch = batch();
    let mut writer = ArrowWriter::try_new(
        File::create_new(&path).unwrap(),
        batch.schema(),
        Some(props),
    )
    .unwrap();
    for _ in 0..400 {
        writer.write(&batch).unwrap();
    }
    writer.flush().unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let t = Table::open(&path);
    remove_file(path).unwrap();
    let t = t.unwrap();
    assert_eq!(t.row_count(), 1203);
    let r = Validator::new(t)
        .expect_unique("id")
        .expect_not_null("name")
        .validate()
        .unwrap();
    assert_eq!(r.results[0].unexpected_count(), Some(1203));
    assert_eq!(r.results[1].unexpected_count(), Some(401));
}
