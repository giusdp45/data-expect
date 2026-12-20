//! Python interface to data-expect.
#[pyo3::pymodule]
mod data_expect {
    use ::data_expect::{Suite, Table};
    use pyo3::{exceptions::PyValueError, prelude::*};

    /// Validate a local CSV, JSON or JSONL file against a GX suite string.
    /// Returns a dictionary in GX BASIC format.
    #[pyfunction]
    fn validate<'py>(
        py: Python<'py>,
        path: String,
        suite_json: String,
    ) -> PyResult<Bound<'py, PyAny>> {
        let report = py
            .detach(|| -> ::data_expect::Result<String> {
                let suite = Suite::from_json(&suite_json)?;
                suite.validate(&Table::open(path)?).to_json()
            })
            .map_err(|err| PyValueError::new_err(err.to_string()))?;
        py.import("json")?.call_method1("loads", (report,))
    }
}
