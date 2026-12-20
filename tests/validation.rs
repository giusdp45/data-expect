#[cfg(any(feature = "arrow", feature = "polars"))]
#[path = "cases/adapters.rs"]
mod adapters;
#[path = "cases/cli.rs"]
mod cli;

use data_expect::{Suite, Table, Validator};
use serde_json::{Value, json};
use std::io::Cursor;

fn csv(s: &str) -> Validator {
    Validator::read_csv(s.as_bytes()).unwrap()
}
fn json_table(s: &str) -> Table {
    Table::read_json(s.as_bytes()).unwrap()
}

fn compare(actual: &Value, expected: &Value, path: &str) {
    match expected {
        Value::Object(map) => {
            assert!(actual.is_object(), "{path}");
            for (key, v) in map {
                let item = actual
                    .get(key)
                    .unwrap_or_else(|| panic!("missing {path}.{key}"));
                compare(item, v, &format!("{path}.{key}"));
            }
        }
        Value::Array(values) => {
            assert_eq!(actual.as_array().unwrap().len(), values.len(), "{path}");
            for (i, v) in values.iter().enumerate() {
                compare(&actual[i], v, &format!("{path}[{i}]"));
            }
        }
        Value::Number(n) => {
            let (a, b) = (actual.as_f64().unwrap(), n.as_f64().unwrap());
            assert!((a - b).abs() < 1e-10, "{path}: {a} differs from {b}");
        }
        _ => assert_eq!(actual, expected, "{path}"),
    }
}

#[test]
fn matches_python_gx_1_25_basic_results() {
    // Produced by tools/gx_reference.py with Python GX and pandas, independent of Rust.
    let suite = Suite::from_json(include_str!("fixtures/suite.json")).unwrap();
    let table = json_table(include_str!("fixtures/orders.json"));
    let expected: Value = serde_json::from_str(include_str!("fixtures/expected.json")).unwrap();
    let actual = suite.validate(&table);
    assert_eq!(actual.results.len(), 25);
    assert_eq!(actual.statistics.successful_expectations, 15);
    compare(&serde_json::to_value(&actual).unwrap(), &expected, "report");
    let again = Suite::from_json(&suite.to_json().unwrap())
        .unwrap()
        .validate(&table);
    assert_eq!(actual.to_json().unwrap(), again.to_json().unwrap());
}

#[test]
fn fluent_csv_and_reuse() {
    let v = csv("name,email,age,salary\n\"Chan, Ana\",a,29,1000\n,b,121,-1\nJo,b,18,0\n")
        .expect_not_null("name")
        .expect_unique("email")
        .expect_between("age", 0, 120)
        .expect_positive("salary");
    let report = v.validate().unwrap();
    assert!(!report.success);
    assert_eq!(report.results[0].unexpected_rows, [2]);
    assert_eq!(report.results[1].unexpected_rows, [2, 3]);
    assert_eq!(report.results[2].unexpected_rows, [2]);
    assert_eq!(report.results[3].unexpected_rows, [2, 3]);
    let other = json_table(r#"[{"name":"Anna","email":"a","age":120,"salary":1}]"#);
    assert!(v.suite("customers").unwrap().validate(&other).success);
}

#[test]
fn mostly_uses_only_applicable_rows() {
    let report = csv("n,id\n1,a\n2,b\n,c\n0,d\n")
        .expect_positive("n")
        .mostly(2. / 3.)
        .expect_positive("n")
        .mostly(0.67)
        .expect_not_null("n")
        .mostly(0.75)
        .validate()
        .unwrap();
    assert!(report.results[0].success);
    assert!(!report.results[1].success);
    assert!(report.results[2].success);
    assert_eq!(report.results[0].result["missing_count"], 1);
    assert_eq!(report.results[0].result["unexpected_percent_total"], 25.);
}

#[test]
fn null_and_empty_domains_do_not_divide_by_zero() {
    for s in ["a,b\n", "a,b\n,1\n,2\n"] {
        let r = csv(s)
            .expect_unique("a")
            .expect_positive("a")
            .expect(
                "expect_column_mean_to_be_between",
                json!({"column":"a","min_value":0}),
            )
            .validate()
            .unwrap();
        assert!(r.results[0].success && r.results[1].success);
        assert!(r.results[0].result["unexpected_percent"].is_null());
        assert!(!r.results[2].success);
        assert!(r.results[2].result["observed_value"].is_null());
    }
}

#[test]
fn reject_invalid_suites_instead_of_skipping_checks() {
    for s in [
        r#"{"name":"empty","expectations":[]}"#,
        r#"{"name":"bad","expectations":[{"type":"expect_table_row_count_to_equal","kwargs":{"value":3}},{"type":"unknown"}]}"#,
        r#"{"name":"bad","expectations":[{"type":"expect_column_to_exist","kwargs":{"column":"x","row_condition":"false"}}]}"#,
        r#"{"name":"bad","expectations":[{"type":"expect_column_to_exist","kwargs":{"column":"x","mostly":0.2}}]}"#,
        r#"{"name":"bad","expectations":[{"type":"expect_column_values_to_be_between","kwargs":{"column":"x","min_value":"4"}}]}"#,
        r#"{"name":"bad","expectations":[{"type":"expect_column_to_exist","kwargs":{}}]}"#,
        r#"{"name":"bad","expectations":[{"type":"expect_column_to_exist","kwargs":{"column":"x"}}],"suite_parameters":{"a":1}}"#,
    ] {
        assert!(Suite::from_json(s).is_err(), "{s}");
    }
    assert!(csv("a\n1\n").expect_regex("a", "[").validate().is_err());
    assert!(csv("a\n1\n").expect_between("a", 2, 1).validate().is_err());
    assert!(
        csv("a\n1\n")
            .expect_between("a", f64::NAN, 1)
            .validate()
            .is_err()
    );
    assert!(
        csv("a\n1\n")
            .expect_unique("a")
            .mostly(1.01)
            .validate()
            .is_err()
    );
    assert!(csv("a\n1\n").mostly(0.1).validate().is_err());
}

#[test]
fn invalid_data_is_a_result_or_an_explicit_read_error() {
    for input in ["", "x,x\n1,2\n", "x,\n1,2\n", "a,b\n1\n"] {
        assert!(Table::read_csv(input.as_bytes()).is_err());
    }
    for input in ["[]", r#"[{"a":1,"a":2}]"#, r#"[{"a":{"b":1}}]"#, r#"[5]"#] {
        assert!(Table::read_json(input.as_bytes()).is_err(), "{input}");
    }
    assert!(Table::from_columns(vec![("a".into(), vec![]), ("b".into(), vec![json!(1)])]).is_err());
    let r = csv("x\nNaN\ninf\noops\n")
        .expect_positive("x")
        .expect_column("y")
        .expect_not_null("y")
        .expect(
            "expect_column_sum_to_be_between",
            json!({"column":"x","min_value":0}),
        )
        .validate()
        .unwrap();
    assert_eq!(r.statistics.successful_expectations, 0);
    assert_eq!(r.results[0].unexpected_count(), Some(3));
    assert_eq!(r.results[2].exception_info["raised_exception"], true);
    assert_eq!(r.results[3].exception_info["raised_exception"], true);
}

#[test]
fn handles_json_lines_and_sparse_columns_in_input_order() {
    let s = "{\"z\":1}\n\n{\"a\":true,\"z\":2}\n{\"a\":false}";
    let t = Table::read_json_lines(Cursor::new(s)).unwrap();
    assert_eq!(t.column_names(), ["z", "a"]);
    assert_eq!(t.column("z").unwrap(), &[json!(1), json!(2), json!(null)]);
    assert_eq!(
        t.column("a").unwrap(),
        &[json!(null), json!(true), json!(false)]
    );
    assert!(Table::read_json_lines("{}".as_bytes()).is_err());
    assert!(
        Table::read_json_lines("{\"a\":3}\n!".as_bytes())
            .unwrap_err()
            .to_string()
            .contains("line 2")
    );
}

#[test]
fn duplicate_count_and_sample_bound() {
    let data = "id\n".to_owned() + &"99\n".repeat(31);
    let r = csv(&data).expect_unique("id").validate().unwrap();
    assert_eq!(r.results[0].unexpected_count(), Some(31));
    assert_eq!(r.results[0].unexpected_rows.len(), 20);
    assert_eq!(
        r.results[0].result["partial_unexpected_list"]
            .as_array()
            .unwrap()
            .len(),
        20
    );
}

#[test]
fn distinctions_between_text_and_numbers() {
    let report = csv("id\n001\n1\n9007199254740992\n9007199254740993\n")
        .expect_unique("id")
        .expect_between("id", 1, 9_007_199_254_740_992_u64)
        .expect_in_set("id", [1, 9_007_199_254_740_992_u64])
        .validate()
        .unwrap();
    assert!(report.results[0].success);
    assert_eq!(report.results[1].unexpected_rows, [4]);
    assert_eq!(report.results[2].unexpected_rows, [4]);
    let report = Validator::new(json_table(r#"[{"n":1},{"n":1.0},{"n":"1"}]"#))
        .expect_unique("n")
        .expect_in_set("n", [1])
        .validate()
        .unwrap();
    assert_eq!(report.results[0].unexpected_rows, [1, 2]);
    assert_eq!(report.results[1].unexpected_rows, [3]);
}

#[test]
fn strings_use_unicode_scalar_length_and_regex_search() {
    let r = csv("text\nhé🐈\nfoo\n")
        .expect_regex("text", "é")
        .expect(
            "expect_column_value_lengths_to_equal",
            json!({"column":"text","value":3}),
        )
        .validate()
        .unwrap();
    assert_eq!(r.results[0].unexpected_rows, [2]);
    assert!(r.results[1].success);
}

#[test]
fn html_escapes_user_data_and_avoids_raw_samples() {
    let v = csv("<img>\nprivate_value\n").expect_regex("<img>", "^ok$");
    let r = v
        .suite("<script>&")
        .unwrap()
        .validate(&Table::read_csv("<img>\nprivate_value\n".as_bytes()).unwrap());
    let html = r.to_html();
    assert!(html.contains("&lt;script&gt;&amp;") && html.contains("&lt;img&gt;"));
    assert!(!html.contains("<img>") && !html.contains("private_value"));
    assert!(r.to_json().unwrap().contains("private_value"));
    assert!(!r.to_string().contains("private_value"));
}

#[test]
fn ks_drift_handles_ties_nulls_and_disjoint_samples() {
    let a = json_table(r#"[{"n":1},{"n":1},{"n":3},{"n":3},{"n":null}]"#);
    let b = json_table(r#"[{"n":1},{"n":2}]"#);
    assert_eq!(a.drift(&a, "n").unwrap().distance, 0.);
    let d = a.drift(&b, "n").unwrap();
    assert_eq!(
        (d.reference_count, d.current_count, d.distance),
        (2, 4, 0.5)
    );
    assert_eq!(
        a.drift(&json_table(r#"[{"n":7}]"#), "n").unwrap().distance,
        1.
    );
    assert!(a.drift(&b, "missing").is_err());
    assert!(a.drift(&json_table(r#"[{"n":"oops"}]"#), "n").is_err());
    assert!(a.drift(&json_table(r#"[{"n":null}]"#), "n").is_err());
}
