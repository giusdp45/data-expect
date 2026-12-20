# Data Expect — Run Great Expectations suites in Rust

Load an existing GX Core 1.x Expectation Suite from JSON and validate your data without installing Python. Use `data-expect` in a Rust application or run it from the command line in CI.

Data Expect supports **24 expectation types**, including null checks, uniqueness, ranges, patterns and summary statistics. It reports unsupported rules and options as errors. See the [GX compatibility guide](https://github.com/giusdp45/data-expect/blob/main/COMPATIBILITY.md) for the full list and differences from the pandas backend.

## Install

Add the library to a Rust project with `cargo add data-expect`. To install the command-line tool, run `cargo install data-expect --locked`.

[Crates.io](https://crates.io/crates/data-expect) · [API documentation](https://docs.rs/data-expect) · [Source code](https://github.com/giusdp45/data-expect)

## Try it locally

From a checkout of the repository, with a current stable Rust toolchain, run

```sh
cargo run --locked --example customers
cargo run --locked -- examples/customers.suite.json examples/customers.csv
```

The example suite checks names, email addresses, ages and salaries. All five checks should pass. To see the report for the deliberately flawed orders fixture, run

```sh
cargo run --locked -- tests/fixtures/suite.json tests/fixtures/orders.json --format html > orders.html
```

That invocation exits with code 1. Open `orders.html` to see which 10 of the 25 checks failed.

## Use the Rust API

Supply your own CSV path in place of the sample file.

```rust
use data_expect::{Result, Validator};

fn main() -> Result<()> {
    let report = Validator::from_csv("examples/customers.csv")?
        .expect_not_null("name")
        .expect_unique("email")
        .expect_between("age", 0, 120)
        .expect_positive("salary")
        .validate()?;
    report.print();
    for check in report.results.iter().filter(|c| !c.success) {
        println!("{} failed on records {:?}", check.expectation_config.kind,
                 check.unexpected_rows);
    }
    Ok(())
}
```

A failed check returns a report with `success == false`. An unreadable file or invalid suite returns an error. For a required field, add `expect_not_null` alongside a range, uniqueness, pattern or set check. Those checks skip nulls.

To allow up to 2% unexpected records, append `.mostly(0.98)` immediately after a row-wise check. To require a nonempty dataset, use `.expect("expect_table_row_count_to_be_between", serde_json::json!({"min_value": 1}))` with `serde_json` as a dependency.

## Reuse a suite

Compile the suite once and evaluate it on each batch.

```rust
use data_expect::{Result, Suite, Table};

fn main() -> Result<()> {
    let suite = Suite::from_json(&std::fs::read_to_string("examples/customers.suite.json")?)?;
    let table = Table::open("examples/customers.csv")?;
    let report = suite.validate(&table);
    println!("{}", report.to_json()?);
    Ok(())
}
```

To save fluent checks, call `validator.suite("customers")?.to_json()?`. To bring checks from Python GX, serialize `suite.to_json_dict()` with Python's `json.dumps`. The input must be a saved suite.

## Inputs and optional features

| Input | Rust entry point | Cargo feature |
|---|---|---|
| CSV with a header | `Table::read_csv(reader)` | default |
| JSON array of flat objects | `Table::read_json(reader)` | default |
| JSON Lines or NDJSON | `Table::read_json_lines(reader)` | default |
| Named scalar columns | `Table::from_columns(columns)` | default |
| Apache Arrow 60 record batch | `Table::from_arrow(&batch)` | `arrow` |
| Parquet file, uncompressed or Snappy | `Table::open("orders.parquet")` | `parquet` |
| Polars 0.55 DataFrame | `Table::from_polars(&df)` | `polars` |

For example, run `cargo build --locked --release --features parquet` to build the CLI with Parquet enabled. Polars may also require a C compiler and platform development tools. Inputs are materialized in memory. Arrow and Polars adapters copy supported scalar values. The library does not stream validation over arbitrarily large files.

## CLI and CI

```sh
cargo install --locked --path .
data-expect examples/customers.suite.json examples/customers.csv
data-expect examples/customers.suite.json examples/customers.csv --format json
data-expect drift examples/customers.csv examples/new_customers.csv age 0.1
```

Exit codes are **0** for a pass, **1** for failed checks and **2** for an input, configuration or usage error. Standard output contains the requested report. Operational errors go to standard error. Use `--format text`, `--format json` or `--format html`.

**Privacy.** JSON can contain up to 20 unexpected values per check, column names, rule arguments and metadata. Treat it as sensitive. Text and HTML show one-based record numbers and aggregate results without raw samples. The percentage counts passing rules, so it is distinct from the fraction of clean rows.

## Distribution drift

`current.drift(&baseline, "age")?` returns the two-sample Kolmogorov–Smirnov distance and both non-null sample counts. The CLI's final argument is the largest distance you will accept, from 0 to 1. The supplied ages have disjoint ranges, giving distance 1 and exit code 1. Choose a threshold using representative data. This metric is descriptive and does not compute a significance level.

## Python binding

The optional PyO3 module lives under `bindings/python` in the source checkout. In a Python 3.11+ virtual environment, build and run it with

```sh
python -m pip install maturin
maturin develop --manifest-path bindings/python/Cargo.toml
python bindings/python/test_binding.py
```

```python
from pathlib import Path
import data_expect

suite = Path("examples/customers.suite.json").read_text(encoding="utf-8")
report = data_expect.validate("examples/customers.csv", suite)
print(report["statistics"])
```

The default Python wheel reads CSV, JSON and JSON Lines. Its runtime does not need pandas or Great Expectations.

## Contributing

Bug reports and pull requests are welcome. [Open an issue](https://github.com/giusdp45/data-expect/issues) with a small example and the expected result, or fork the repository and submit a pull request against `main`. Use synthetic examples so reports and fixtures contain no private records.

```sh
cargo fmt --all --check
cargo test --locked
cargo test --locked --all-features
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo bench --locked --bench validation
```

The benchmark separately measures parsing and validation of 100,000 rows using a compiled suite. The [compatibility guide](https://github.com/giusdp45/data-expect/blob/main/COMPATIBILITY.md) explains the independent Python reference test. For a new expectation, include a passing case, a failing case and a reference fixture where applicable.

Released under the [MIT license](https://github.com/giusdp45/data-expect/blob/main/LICENSE). This project is independent of Great Expectations.
