use data_expect::{Suite, Table};
use std::io::{self, Write};
use std::process::ExitCode;

const HELP: &str = "Data Expect — Run Great Expectations suites in Rust

Supports 24 GX Core 1.x expectation types.

data-expect <suite.json> <data.csv|json|jsonl|parquet> [--format text|json|html]
data-expect drift <baseline> <current> <column> <max-distance>

Output goes to stdout. JSON may contain sample values.
Exit status: 0 passed, 1 failed, 2 invalid input or configuration.";

fn run() -> Result<bool, Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stdout = io::stdout().lock();
    match args.as_slice() {
        [cmd] if cmd == "-h" || cmd == "--help" => {
            writeln!(stdout, "{HELP}")?;
            return Ok(true);
        }
        [cmd] if cmd == "--version" => {
            writeln!(stdout, "data-expect {}", env!("CARGO_PKG_VERSION"))?;
            return Ok(true);
        }
        [cmd, baseline, current, column, threshold] if cmd == "drift" => {
            let max: f64 = threshold.parse()?;
            if !(0.0..=1.0).contains(&max) {
                return Err("max-distance must be in [0, 1]".into());
            }
            let metric = Table::open(current)?.drift(&Table::open(baseline)?, column)?;
            let success = metric.distance <= max;
            writeln!(
                stdout,
                "{}",
                serde_json::json!({"success":success,"column":column,"max_distance":max,"ks":metric})
            )?;
            return Ok(success);
        }
        _ => {}
    }
    let (suite, data, format) = match args.as_slice() {
        [suite, data] => (suite, data, "text"),
        [suite, data, flag, format] if flag == "--format" => (suite, data, format.as_str()),
        _ => return Err(HELP.into()),
    };
    let suite = Suite::from_json(&std::fs::read_to_string(suite)?)?;
    let report = suite.validate(&Table::open(data)?);
    let output = match format {
        "text" => report.to_string(),
        "json" => report.to_json()?,
        "html" => report.to_html(),
        _ => return Err("expected text, json or html".into()),
    };
    writeln!(stdout, "{output}")?;
    Ok(report.success)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("data-expect: {e}");
            ExitCode::from(2)
        }
    }
}
