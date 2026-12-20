use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_data-expect"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn exit_codes_and_formats() {
    let pass = run(&["examples/customers.suite.json", "examples/customers.csv"]);
    assert!(pass.status.success(), "{pass:?}");
    assert!(String::from_utf8_lossy(&pass.stdout).contains("checks passed"));
    let bad = run(&[
        "tests/fixtures/suite.json",
        "tests/fixtures/orders.json",
        "--format",
        "json",
    ]);
    assert_eq!(bad.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(report["statistics"]["unsuccessful_expectations"], 10);
    let html = run(&[
        "tests/fixtures/suite.json",
        "tests/fixtures/orders.json",
        "--format",
        "html",
    ]);
    assert_eq!(html.status.code(), Some(1));
    assert!(html.stdout.starts_with(b"<!doctype html>"));
    let error = run(&["tests/fixtures/orders.json", "examples/customers.csv"]);
    assert_eq!(error.status.code(), Some(2));
    assert!(error.stdout.is_empty());
    assert!(!error.stderr.is_empty());
}

#[test]
fn drift_gates() {
    let data = "tests/fixtures/orders.json";
    let ok = run(&["drift", data, data, "amount", "0"]);
    assert!(ok.status.success());
    let json: serde_json::Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(json["ks"]["distance"], 0.);
    assert_eq!(
        run(&["drift", data, data, "amount", "2"]).status.code(),
        Some(2)
    );
    assert_eq!(
        run(&[
            "drift",
            "examples/customers.csv",
            "examples/new_customers.csv",
            "age",
            "0.1"
        ])
        .status
        .code(),
        Some(1)
    );
}
