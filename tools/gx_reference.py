"""Regenerate the GX 1.25 reference suite and compare a Rust report to pandas."""
import argparse
import json
import math
import os
from pathlib import Path

os.environ["GX_ANALYTICS_ENABLED"] = "false"
import great_expectations as gx
import pandas as pd
from great_expectations import expectations as ex
from great_expectations.core.expectation_validation_result import (
    ExpectationSuiteValidationResultSchema,
)

FIXTURES = Path(__file__).resolve().parents[1] / "tests" / "fixtures"


def reference():
    assert gx.__version__ == "1.25.0", "Use great-expectations==1.25.0"
    frame = pd.DataFrame(json.loads((FIXTURES / "orders.json").read_text()))
    context = gx.get_context(mode="ephemeral")
    source = context.data_sources.add_pandas("demo")
    asset = source.add_dataframe_asset("orders")
    batch = asset.add_batch_definition_whole_dataframe("all").get_batch(
        batch_parameters={"dataframe": frame}
    )
    suite = gx.ExpectationSuite(name="orders", expectations=[
        ex.ExpectTableRowCountToEqual(value=6),
        ex.ExpectTableRowCountToBeBetween(min_value=8),
        ex.ExpectTableColumnCountToEqual(value=4),
        ex.ExpectTableColumnCountToBeBetween(max_value=5),
        ex.ExpectTableColumnsToMatchOrderedList(column_list=list(frame.columns)),
        ex.ExpectColumnToExist(column="id", column_index=0),
        ex.ExpectColumnToExist(column="missing"),
        ex.ExpectColumnValuesToBeUnique(column="id"),
        ex.ExpectColumnValuesToNotBeNull(column="region", mostly=0.8),
        ex.ExpectColumnValuesToBeNull(column="coupon"),
        ex.ExpectColumnValuesToBeBetween(column="amount", min_value=0, strict_min=True, mostly=0.6),
        ex.ExpectColumnValuesToBeInSet(column="region", value_set=["US", "GB", "FR"]),
        ex.ExpectColumnValuesToNotBeInSet(column="region", value_set=["xx"]),
        ex.ExpectColumnValuesToMatchRegex(column="region", regex="^[A-Z]{2}$"),
        ex.ExpectColumnValuesToNotMatchRegex(column="region", regex="x"),
        ex.ExpectColumnValueLengthsToEqual(column="region", value=2),
        ex.ExpectColumnValueLengthsToBeBetween(column="region", min_value=1, max_value=3),
        ex.ExpectColumnMinToBeBetween(column="amount", min_value=0),
        ex.ExpectColumnMaxToBeBetween(column="amount", max_value=30),
        ex.ExpectColumnMeanToBeBetween(column="amount", min_value=10, max_value=12),
        ex.ExpectColumnMedianToBeBetween(column="amount", min_value=11),
        ex.ExpectColumnSumToBeBetween(column="amount", max_value=50),
        ex.ExpectColumnStdevToBeBetween(column="amount", min_value=5),
        ex.ExpectColumnUniqueValueCountToBeBetween(column="region", max_value=4),
        ex.ExpectColumnProportionOfUniqueValuesToBeBetween(column="region", min_value=0.9),
    ])
    raw_suite = suite.to_json_dict()
    result = batch.validate(suite, result_format="BASIC").to_json_dict()
    for item in result["results"]:
        assert not item["exception_info"]["raised_exception"], item
        item["expectation_config"]["kwargs"].pop("batch_id", None)
    # Omit run-specific ids, timestamps and environment details.
    result.pop("meta")
    result.pop("id", None)
    # GX groups results by column. The Rust API keeps the input order.
    ordered = []
    for config in raw_suite["expectations"]:
        match = next(item for item in result["results"] if item["expectation_config"] == config)
        ordered.append(match)
        result["results"].remove(match)
    assert not result["results"]
    result["results"] = ordered
    return raw_suite, result


def compare(actual, expected, path="report"):
    if isinstance(expected, dict):
        for key, value in expected.items():
            compare(actual[key], value, f"{path}.{key}")
    elif isinstance(expected, list):
        assert len(actual) == len(expected), path
        for i, value in enumerate(expected):
            compare(actual[i], value, f"{path}[{i}]")
    elif isinstance(expected, float):
        assert math.isclose(actual, expected, abs_tol=1e-10), (path, actual, expected)
    else:
        assert actual == expected, (path, actual, expected)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Refresh committed fixtures")
    parser.add_argument("--report", type=Path, help="Check JSON produced by the Rust CLI")
    args = parser.parse_args()
    suite, result = reference()
    for name, value in [("suite", suite), ("expected", result)]:
        path = FIXTURES / f"{name}.json"
        if args.write:
            path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n", encoding="utf-8")
        else:
            compare(json.loads(path.read_text(encoding="utf-8")), value)
    if args.report:
        report = json.loads(args.report.read_text(encoding="utf-8"))
        compare(report, result)
        loaded = ExpectationSuiteValidationResultSchema().load(report)
        assert loaded.success == result["success"]
    print(result["statistics"])
