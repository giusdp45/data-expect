# GX Core compatibility

The target is a portable subset of the GX Core **1.x** JSON suite and BASIC result formats. The checked reference uses GX **1.25.0** with the pandas backend. A suite must contain a nonempty `name` and an `expectations` array. Every item requires a `type` and uses `kwargs` for literal arguments.

```json
{
  "name": "payments",
  "expectations": [
    {"type": "expect_column_values_to_not_be_null", "kwargs": {"column": "price"}},
    {"type": "expect_column_values_to_be_between", "kwargs": {"column": "price", "min_value": 0, "strict_min": true, "mostly": 0.99}}
  ]
}
```

## Supported types

Every column expectation takes `column`. Ranges require at least one numeric `min_value` or `max_value`. Endpoints are inclusive by default. Set `strict_min` or `strict_max` to exclude an endpoint. All row-wise checks accept `mostly` in [0, 1], defaulting to 1.

| Table and schema | Arguments beyond the column name |
|---|---|
| `expect_table_row_count_to_equal` | `value` |
| `expect_table_row_count_to_be_between` | Range |
| `expect_table_column_count_to_equal` | `value` |
| `expect_table_column_count_to_be_between` | Range |
| `expect_table_columns_to_match_ordered_list` | `column_list` array |
| `expect_column_to_exist` | Optional zero-based `column_index` |

| Row-wise checks | Semantics |
|---|---|
| `expect_column_values_to_not_be_null` | Evaluate every row |
| `expect_column_values_to_be_null` | Evaluate every row |
| `expect_column_values_to_be_unique` | Flag every occurrence of each repeated value |
| `expect_column_values_to_be_between` | Numeric range |
| `expect_column_values_to_be_in_set` | `value_set` array of scalars |
| `expect_column_values_to_not_be_in_set` | Exclude `value_set` |
| `expect_column_values_to_match_regex` | Search for `regex` |
| `expect_column_values_to_not_match_regex` | Reject matches for `regex` |
| `expect_column_value_lengths_to_equal` | Unicode scalar count equals `value` |
| `expect_column_value_lengths_to_be_between` | Unicode scalar count in range |

| Column aggregates | Statistic evaluated against a range |
|---|---|
| `expect_column_min_to_be_between` | Numeric minimum |
| `expect_column_max_to_be_between` | Numeric maximum |
| `expect_column_mean_to_be_between` | Arithmetic mean |
| `expect_column_median_to_be_between` | Median, averaging the middle pair for even counts |
| `expect_column_sum_to_be_between` | Sum |
| `expect_column_stdev_to_be_between` | Sample standard deviation, denominator n − 1 |
| `expect_column_unique_value_count_to_be_between` | Number of distinct non-null values |
| `expect_column_proportion_of_unique_values_to_be_between` | Distinct count divided by non-null count |

## Behavioral boundaries

- Except for the two null checks, row-wise checks and aggregates skip nulls. A row-wise rule passes with no applicable records. An undefined aggregate fails with a null observed value. Distinct count is zero for an all-null column. A missing column fails checks that require it.
- A row-wise rule passes when the proportion of applicable rows satisfying it is at least `mostly`. Counts and the first 20 unexpected values still describe actual violations. Rust exposes record numbers separately. A CSV record may span several physical lines.
- Empty CSV cells, including quoted empty cells, become null. All other fields retain their text for uniqueness and regex checks. Numeric rules also parse numeric strings. CSV set membership accepts exact text or a numeric match. JSON strings stay distinct from numbers for membership and uniqueness. Missing keys become null. JSON column order follows first appearance. Duplicate headers, duplicate record keys and nested values are rejected.
- Arrow and Polars support primitive strings, booleans, nulls, signed and unsigned 8–64 bit integers and finite 32/64 bit floats. Dates, decimals, dictionary arrays and nested types require conversion first. Aggregate arithmetic uses double precision. Use integer bounds or string identifiers to preserve large IDs.
- The Rust regex language excludes backreferences and lookaround. Use anchors for full-string matching. Non-string values fail both regex and length checks. A nonnumeric value fails a numeric range check and makes numeric aggregates fail.
- Results keep suite order. GX can group results by column. The report excludes backend-specific batch IDs, timestamps and execution metadata. It records `data_expect_version`. Top-level suite metadata and notes are omitted on export. The suite name, checks and their arguments are retained. Severity is advisory. Every failed check contributes to failure.
- The input is a static 1.x suite. Legacy `expectation_type` documents, conditional rows, nonempty suite parameters, custom expectations, SQL backends, checkpoints and GX Cloud workflows are outside this release. Unknown options produce an error.

## Reproduce the reference check

From the checkout in an isolated Python 3.12 environment, install `great-expectations==1.25.0` and `pandas==3.1.2`. Build the CLI and run the following commands. The first validation should exit with code 1 because the input intentionally contains violations.

```sh
cargo build --locked
target/debug/data-expect tests/fixtures/suite.json tests/fixtures/orders.json --format json > target/report.json
python tools/gx_reference.py --report target/report.json
```

The script executes GX on the six orders, removes run-specific metadata, restores input order and compares the rules, results and statistics. It also loads the Rust report through GX's validation result schema. The reference has 25 checks across 24 types, including both a present and an absent column. Fifteen pass and ten fail.

Use `python tools/gx_reference.py --write` only when intentionally refreshing the two GX fixtures. Inspect their changes before accepting them. Regular Rust tests compare against the checked-in fixtures offline.
