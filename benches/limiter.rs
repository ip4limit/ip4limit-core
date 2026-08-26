use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use ip4limit::FixedWindowRateLimiter;
use std::hint::black_box;

/// Benchmarks existing addresses, rollover, and insertion workloads.
///
/// # Arguments
///
/// * `c` - Criterion benchmark context.
fn limiter_benchmarks(c: &mut Criterion) {
    c.bench_function("existing_ipv4_same_window", |b| {
        let mut limiter = FixedWindowRateLimiter::new(u64::MAX, 60);
        b.iter(|| black_box(limiter.check_u32(black_box(0xc000_0201), black_box(120))));
    });

    c.bench_function("existing_ipv4_window_rollover", |b| {
        let mut limiter = FixedWindowRateLimiter::new(u64::MAX, 1);
        let mut timestamp = 0_u64;
        b.iter(|| {
            timestamp = timestamp.wrapping_add(1);
            black_box(limiter.check_u32(black_box(0xc000_0201), black_box(timestamp)))
        });
    });

    let mut group = c.benchmark_group("new_ipv4_addresses");
    for address_count in [1_000_u32, 100_000] {
        group.throughput(Throughput::Elements(u64::from(address_count)));
        group.bench_with_input(
            BenchmarkId::from_parameter(address_count),
            &address_count,
            |b, &address_count| {
                b.iter_batched(
                    || FixedWindowRateLimiter::new(100, 60),
                    |mut limiter| {
                        for ip in 0..address_count {
                            black_box(limiter.check_u32(black_box(ip), black_box(120)));
                        }
                    },
                    criterion::BatchSize::SmallInput,
                );
            },
        );
    }
    group.finish();
}

criterion_group!(benches, limiter_benchmarks);
criterion_main!(benches);
