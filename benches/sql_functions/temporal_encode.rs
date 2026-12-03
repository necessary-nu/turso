//! The input of the PostgreSQL date and time types.

use divan::black_box;
use turso_benches::Bencher;
use turso_core::{exec_temporal_encode, Value};

fn bench_encode(bencher: Bencher, text: &str, type_name: &str) {
    let value = Value::build_text(text.to_string());
    let ty = Value::build_text(type_name.to_string());
    assert!(
        exec_temporal_encode(&value, &ty).is_ok(),
        "{text} as {type_name}"
    );
    bencher.bench_local(|| black_box(exec_temporal_encode(black_box(&value), black_box(&ty))));
}

#[turso_macros::divan_bench]
fn encode_date(bencher: Bencher) {
    bench_encode(bencher, "2024-01-05", "date");
}

#[turso_macros::divan_bench]
fn encode_date_month_name(bencher: Bencher) {
    bench_encode(bencher, "5 Jan 2024", "date");
}

#[turso_macros::divan_bench]
fn encode_timestamp(bencher: Bencher) {
    bench_encode(bencher, "2024-01-05 10:00:00.123456", "timestamp");
}

#[turso_macros::divan_bench]
fn encode_timestamptz(bencher: Bencher) {
    bench_encode(bencher, "2024-01-05 10:00:00+02", "timestamptz");
}
