"""Run from the root of a checkout after installing the local wheel."""
from pathlib import Path
import data_expect

fixtures = Path("tests/fixtures")
report = data_expect.validate(str(fixtures / "orders.json"), (fixtures / "suite.json").read_text())
assert report["success"] is False
assert report["statistics"]["successful_expectations"] == 15
assert report["statistics"]["unsuccessful_expectations"] == 10
try:
    data_expect.validate(str(fixtures / "orders.json"), "{}")
except ValueError:
    pass
else:
    raise AssertionError("Invalid suite did not produce ValueError")
print("Python binding passed")
