//! Benchmarks for the date and time functions that only SQL can call: the
//! functions of the time extension, and the PostgreSQL date and time
//! functions.
//!
//! Each query applies one function to each row of a table of `ROWS` rows and
//! counts the results, so the function calls, and not the statement, take
//! most of the time.
//!
//! Run:  cargo bench -p turso_benches --bench datetime_sql_benchmark
use divan::{black_box, AllocProfiler};
use mimalloc::MiMalloc;
use std::sync::Arc;
use turso_benches::Bencher;
use turso_core::{
    ConnectOpts, Connection, Database, MemoryIO, SessionRole, Statement, StepResult, Value,
};
use turso_sqlite::SqliteDialect;

#[global_allocator]
static ALLOC: AllocProfiler<MiMalloc> = AllocProfiler::new(MiMalloc);

const ROWS: i64 = 1000;

#[cfg(not(feature = "codspeed"))]
fn main() {
    divan::Divan::default().sample_count(100).main();
}

#[cfg(feature = "codspeed")]
fn main() {
    divan::main();
}

#[turso_macros::divan_bench]
fn time_unix(bencher: Bencher) {
    bench_time(bencher, "SELECT count(time_unix(v)) FROM t");
}

#[turso_macros::divan_bench]
fn time_fmt_iso(bencher: Bencher) {
    bench_time(bencher, "SELECT count(time_fmt_iso(time_unix(v))) FROM t");
}

#[turso_macros::divan_bench]
fn time_parse_rfc3339(bencher: Bencher) {
    bench_time(bencher, "SELECT count(time_parse(rfc3339)) FROM t");
}

#[turso_macros::divan_bench]
fn time_parse_plain(bencher: Bencher) {
    bench_time(bencher, "SELECT count(time_parse(plain)) FROM t");
}

#[turso_macros::divan_bench]
fn time_date(bencher: Bencher) {
    bench_time(
        bencher,
        "SELECT count(time_date(2000 + v % 50, v % 12 + 1, v % 28 + 1, 12, 30, 45)) FROM t",
    );
}

#[turso_macros::divan_bench]
fn time_add(bencher: Bencher) {
    bench_time(
        bencher,
        "SELECT count(time_add(time_unix(v), 90061000000123)) FROM t",
    );
}

#[turso_macros::divan_bench]
fn time_add_date(bencher: Bencher) {
    bench_time(
        bencher,
        "SELECT count(time_add_date(time_unix(v), 1, 2, 3)) FROM t",
    );
}

#[turso_macros::divan_bench]
fn time_sub(bencher: Bencher) {
    bench_time(
        bencher,
        "SELECT count(time_sub(time_unix(v), time_unix(v - 90061))) FROM t",
    );
}

#[turso_macros::divan_bench]
fn time_trunc_hour(bencher: Bencher) {
    bench_time(
        bencher,
        "SELECT count(time_trunc(time_unix(v), 'hour')) FROM t",
    );
}

#[turso_macros::divan_bench]
fn time_round_7s(bencher: Bencher) {
    bench_time(
        bencher,
        "SELECT count(time_round(time_unix(v), 7000000000)) FROM t",
    );
}

#[turso_macros::divan_bench]
fn time_get_isoweek(bencher: Bencher) {
    bench_time(
        bencher,
        "SELECT count(time_get_isoweek(time_unix(v))) FROM t",
    );
}

#[turso_macros::divan_bench]
fn pg_date_trunc_hour(bencher: Bencher) {
    bench_pg(bencher, "SELECT count(date_trunc('hour', at)) FROM ev");
}

#[turso_macros::divan_bench]
fn pg_timestamp_plus_interval(bencher: Bencher) {
    bench_pg(
        bencher,
        "SELECT count(at + interval '1 month 2 days 3 hours 4 minutes 5 seconds') FROM ev",
    );
}

/// Runs `sql` on a table `t` of `ROWS` rows. `v` holds Unix seconds, and
/// `rfc3339` and `plain` hold dates and times in the two text forms that
/// `time_parse` reads.
fn bench_time(bencher: Bencher, sql: &str) {
    #[allow(clippy::arc_with_non_send_sync)]
    let io = Arc::new(MemoryIO::new());
    let db = Database::open_file(io, ":memory:", Arc::new(SqliteDialect)).unwrap();
    let conn = db
        .connect(ConnectOpts::new(SessionRole::Superuser))
        .unwrap();
    execute(
        &db,
        &conn,
        "CREATE TABLE t(v INTEGER, rfc3339 TEXT, plain TEXT)",
    );
    execute(&db, &conn, "BEGIN");
    let mut insert = conn.prepare("INSERT INTO t VALUES (?1, ?2, ?3)").unwrap();
    for i in 0..ROWS {
        let (month, day, hour) = (i % 12 + 1, i % 28 + 1, i % 24);
        let values = [
            Value::from_i64(1_700_000_000 + i * 86_400 + i * 3_607),
            Value::build_text(format!(
                "2024-{month:02}-{day:02}T{hour:02}:30:45.123456789+02:00"
            )),
            Value::build_text(format!("2024-{month:02}-{day:02} {hour:02}:30:45")),
        ];
        for (index, value) in values.into_iter().enumerate() {
            insert
                .bind_at((index + 1).try_into().unwrap(), value)
                .unwrap();
        }
        step_to_end(&db, &mut insert);
    }
    execute(&db, &conn, "COMMIT");

    let mut stmt = conn.prepare(sql).unwrap();
    // A function that returned NULL or failed on a row would lower the count
    // or fail the step.
    assert_eq!(count(&db, &mut stmt), ROWS, "{sql}");
    bencher.bench_local(|| count(black_box(&db), black_box(&mut stmt)));
}

fn bench_pg(bencher: Bencher, sql: &str) {
    let (_io, db) = turso_pg::open_database(
        ":memory:",
        None,
        turso_pg::OpenFlags::default(),
        turso_pg::DatabaseOpts::new(),
    )
    .unwrap();
    let conn = turso_pg::Connection::connect(&db).unwrap();
    conn.execute("CREATE TABLE ev (at timestamp)").unwrap();
    let rows: Vec<String> = (0..ROWS)
        .map(|i| {
            format!(
                "('2024-{:02}-{:02} {:02}:30:45.123456')",
                i % 12 + 1,
                i % 28 + 1,
                i % 24
            )
        })
        .collect();
    conn.execute(format!("INSERT INTO ev VALUES {}", rows.join(", ")))
        .unwrap();

    let mut stmt = conn.prepare(sql).unwrap();
    let result = stmt.run_collect_rows().unwrap();
    stmt.reset().unwrap();
    assert_eq!(result, [[Value::from_i64(ROWS)]], "{sql}");
    bencher.bench_local(|| {
        let result = stmt.run_collect_rows().unwrap();
        stmt.reset().unwrap();
        black_box(result)
    });
}

fn execute(db: &Database, conn: &Arc<Connection>, sql: &str) {
    let mut stmt = conn.prepare(sql).unwrap();
    step_to_end(db, &mut stmt);
}

/// Steps `stmt` to the end, resets it and returns the integer in the first
/// column of its one row.
fn count(db: &Database, stmt: &mut Statement) -> i64 {
    let mut result = None;
    loop {
        match stmt.step().unwrap() {
            StepResult::Row => result = Some(stmt.row().unwrap().get::<i64>(0).unwrap()),
            StepResult::IO | StepResult::Yield | StepResult::Sleep { .. } => db.io.step().unwrap(),
            StepResult::Done => break,
            StepResult::Interrupt | StepResult::Busy => unreachable!(),
        }
    }
    stmt.reset().unwrap();
    result.expect("the query returns one row")
}

fn step_to_end(db: &Database, stmt: &mut Statement) {
    loop {
        match stmt.step().unwrap() {
            StepResult::Row => {}
            StepResult::IO | StepResult::Yield | StepResult::Sleep { .. } => db.io.step().unwrap(),
            StepResult::Done => break,
            StepResult::Interrupt | StepResult::Busy => unreachable!(),
        }
    }
    stmt.reset().unwrap();
}
