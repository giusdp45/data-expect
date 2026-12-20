use data_expect::{Result, Validator};
fn main() -> Result<()> {
    let report = Validator::from_csv("examples/customers.csv")?
        .expect_not_null("name")
        .expect_unique("email")
        .expect_between("age", 0, 120)
        .expect_positive("salary")
        .validate()?;
    report.print();
    assert!(report.success);
    Ok(())
}
