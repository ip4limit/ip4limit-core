use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use ip4limit::{FixedWindowRateLimiter, services::rate_limiter::CheckResult};
use std::hint::black_box;

/// Benchmarks existing addresses, rollover, and insertion workloads.
///
/// # Arguments
///
/// * `c` - Criterion benchmark context.
fn limiter_benchmarks(c: &mut Criterion) {
    c.bench_function("existing_ipv4_allowed", |b| {
        let mut limiter = FixedWindowRateLimiter::new(u64::MAX, 60);
        black_box(limiter.check_u32_result(0xc000_0201, 120));
        b.iter(|| black_box(limiter.check_u32_result(black_box(0xc000_0201), black_box(120))));
    });

    c.bench_function("existing_ipv4_blocked", |b| {
        let mut limiter = FixedWindowRateLimiter::new(0, 60);
        assert_eq!(
            limiter.check_u32_result(0xc000_0201, 120),
            CheckResult::NewlyBlocked
        );
        b.iter(|| black_box(limiter.check_u32_result(black_box(0xc000_0201), black_box(120))));
    });

    c.bench_function("existing_ipv4_window_rollover", |b| {
        let mut limiter = FixedWindowRateLimiter::new(u64::MAX, 1);
        let mut timestamp = 0_u64;
        b.iter(|| {
            timestamp = timestamp.wrapping_add(1);
            black_box(limiter.check_u32_result(black_box(0xc000_0201), black_box(timestamp)))
        });
    });

    c.bench_function("newly_blocked_on_rollover", |b| {
        let mut limiter = FixedWindowRateLimiter::new(0, 1);
        let mut timestamp = 0_u64;
        b.iter(|| {
            timestamp = timestamp.wrapping_add(1);
            black_box(limiter.check_u32_result(black_box(0xc000_0201), black_box(timestamp)))
        });
    });

    let mut group = c.benchmark_group("new_ipv4_addresses");
    group.sample_size(50);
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
                            black_box(limiter.check_u32_result(black_box(ip), black_box(120)));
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
