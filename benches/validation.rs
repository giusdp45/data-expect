use data_expect::{Result, Table, Validator};
use std::fmt::Write;
use std::hint::black_box;
use std::time::{Duration, Instant};

fn measure(mut task: impl FnMut(), repetitions: u32) -> Duration {
    task();
    let start = Instant::now();
    for _ in 0..repetitions {
        task();
    }
    start.elapsed() / repetitions
}

fn main() -> Result<()> {
    let count = if cfg!(debug_assertions) {
        1_000
    } else {
        100_000
    };
    let repetitions = 10;
    let mut csv = String::from("id,age,market\n");
    for i in 0..count {
        writeln!(csv, "{i},{},US", i % 100).unwrap();
    }
    let table = Table::read_csv(csv.as_bytes())?;
    let suite = Validator::read_csv("id,age,market\n".as_bytes())?
        .expect_unique("id")
        .expect_not_null("age")
        .expect_between("age", 0, 99)
        .expect_regex("market", "^[A-Z]{2}$")
        .suite("bench")?;
    assert_eq!(table.row_count(), count);
    assert!(suite.validate(&table).success);
    let load = measure(
        || {
            black_box(Table::read_csv(black_box(csv.as_bytes())).unwrap());
        },
        repetitions,
    );
    let validate = measure(
        || {
            black_box(suite.validate(black_box(&table)));
        },
        repetitions,
    );
    println!("{count} rows, 3 columns, 4 checks, mean of {repetitions} runs");
    println!("CSV to table {load:?}, validate in memory {validate:?}");
    Ok(())
}
