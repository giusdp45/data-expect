use crate::{Expectation, Result, Suite, Table, number::Numeric, suite::Bounds};
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt::{self, Write};

/// Individual outcome in GX BASIC result format.
#[derive(Clone, Debug, Serialize)]
pub struct CheckResult {
    pub success: bool,
    pub expectation_config: Expectation,
    /// Map metrics, an observed aggregate, or an empty object for existence tests.
    pub result: Value,
    pub meta: Value,
    pub exception_info: Value,
    /// One-based data records for the first 20 violations, omitted from GX JSON.
    #[serde(skip)]
    pub unexpected_rows: Vec<usize>,
}

impl CheckResult {
    pub(crate) fn new(expectation_config: Expectation) -> Self {
        Self {
            success: false,
            expectation_config,
            result: json!({}),
            meta: json!({}),
            exception_info: json!({"raised_exception":false, "exception_message":null,"exception_traceback":null}),
            unexpected_rows: vec![],
        }
    }

    pub(crate) fn fail(&mut self, message: &str) {
        self.success = false;
        self.exception_info["raised_exception"] = json!(true);
        self.exception_info["exception_message"] = json!(message);
    }

    pub(crate) fn measure(&mut self, value: Option<Numeric>, bounds: &Bounds) {
        self.success = value.is_some_and(|v| bounds.contains(v));
        self.result = json!({"observed_value":value.map(Numeric::json)});
    }

    /// Number of individual violations for a row-wise check, including tolerated failures.
    pub fn unexpected_count(&self) -> Option<u64> {
        self.result["unexpected_count"].as_u64()
    }

    fn detail(&self) -> String {
        if let Some(msg) = self.exception_info["exception_message"].as_str() {
            return msg.to_owned();
        }
        if let Some(n) = self.unexpected_count() {
            let mut s = format!("{n} unexpected");
            if !self.unexpected_rows.is_empty() {
                let _ = write!(s, ", rows {:?}", self.unexpected_rows);
            }
            return s;
        }
        if let Some(v) = self.result.get("observed_value") {
            return format!("observed {v}");
        }
        if self.success {
            "found".into()
        } else {
            "missing or misplaced".into()
        }
    }
    fn column(&self) -> &str {
        self.expectation_config
            .kwargs
            .get("column")
            .and_then(Value::as_str)
            .unwrap_or("(table)")
    }
}

/// Counts of rules. The percentage is per expectation, not per record.
#[derive(Clone, Debug, Serialize)]
pub struct Statistics {
    pub evaluated_expectations: usize,
    pub successful_expectations: usize,
    pub unsuccessful_expectations: usize,
    pub success_percent: f64,
}

/// Validation results. JSON includes up to 20 unexpected values per row-wise rule.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub success: bool,
    pub results: Vec<CheckResult>,
    pub statistics: Statistics,
    pub suite_name: String,
    pub suite_parameters: Value,
    pub meta: Value,
}

impl Report {
    pub(crate) fn evaluate(suite: &Suite, table: &Table) -> Self {
        let results: Vec<_> = suite.checks.iter().map(|c| c.evaluate(table)).collect();
        let total = results.len();
        let passed = results.iter().filter(|r| r.success).count();
        let statistics = Statistics {
            evaluated_expectations: total,
            successful_expectations: passed,
            unsuccessful_expectations: total - passed,
            success_percent: passed as f64 / total as f64 * 100.,
        };
        Self {
            success: passed == total,
            results,
            statistics,
            suite_name: suite.name.clone(),
            suite_parameters: json!({}),
            meta: json!({"data_expect_version":env!("CARGO_PKG_VERSION")}),
        }
    }

    /// Serialize in the GX 1.x BASIC shape. Treat this as potentially sensitive.
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Print a concise text report without raw sample values.
    pub fn print(&self) {
        println!("{self}");
    }

    /// Render a standalone report. No JavaScript, network requests or raw sample values.
    pub fn to_html(&self) -> String {
        fn escape(text: &str) -> String {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace('\'', "&#39;")
        }
        let title = escape(&self.suite_name);
        let mut html = format!(
            r#"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>Validation · {title}</title>
<style>
*{{box-sizing:border-box}} body{{margin:0 auto;max-width:70rem;padding:5vw 4vw;background:#f8faf9;color:#142d32;font:16px/1.5 system-ui,sans-serif}}
header{{border-top:5px solid #117264;padding-top:1.5rem}} h1{{font-size:clamp(2rem,4vw,3rem);margin:.5rem 0;overflow-wrap:anywhere}}
small,th{{font-size:.76rem;letter-spacing:.08em;text-transform:uppercase}} section{{overflow:auto;margin-top:2rem}}
table{{width:100%;text-align:left;border-collapse:collapse;background:white}}td,th{{padding:1rem;border-bottom:1px solid #dfe6e5}}
th{{background:#e8efed}}td:nth-child(3){{font: .85rem/1.5 monospace;overflow-wrap:anywhere}} .pass{{color:#096450}} .fail{{color:#ac3220}} strong{{font-size:.87rem}}
</style></head><body><header><small>Data Expect · Validation report</small><h1>{title}</h1>
<p>{} of {} checks passed ({:.1}%)</p></header><section><table>
<thead><tr><th>Result</th><th>Column</th><th>Expectation</th><th>Details</th></tr></thead><tbody>"#,
            self.statistics.successful_expectations,
            self.statistics.evaluated_expectations,
            self.statistics.success_percent
        );
        for r in &self.results {
            let state = if r.success { "pass" } else { "fail" };
            let _ = write!(
                html,
                r#"<tr><td><strong class="{state}">{}</strong></td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                state.to_uppercase(),
                escape(r.column()),
                escape(&r.expectation_config.kind),
                escape(&r.detail())
            );
        }
        html.push_str("</tbody></table></section><p>Row numbers start at 1 and exclude the header. At most 20 are shown for each check.</p></body></html>");
        html
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Suite {:?}", self.suite_name)?;
        for r in &self.results {
            writeln!(
                f,
                "{}  {:?}  {}  ({})",
                if r.success { "PASS" } else { "FAIL" },
                r.column(),
                r.expectation_config.kind,
                r.detail()
            )?;
        }
        write!(
            f,
            "{} of {} checks passed ({:.1}%)",
            self.statistics.successful_expectations,
            self.statistics.evaluated_expectations,
            self.statistics.success_percent
        )
    }
}
