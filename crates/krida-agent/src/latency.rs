//! Bounded-memory latency statistics for agent request timing.
//!
//! A long-running agent must be able to report a latency distribution without
//! retaining every sample. Values are recorded in microseconds into exact
//! buckets below 64 µs and then into 64 sub-buckets per power of two, which
//! bounds the relative bucket width to about 1.6 %. Minimum, maximum, count and
//! sum stay exact; percentiles are reported as the conservative upper edge of
//! the bucket holding the nearest-rank sample, clamped to the exact maximum.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Values below this many microseconds fill one exact bucket each.
const EXACT_BUCKETS: usize = 64;
/// Number of sub-buckets per power-of-two octave.
const SUB_BUCKETS: usize = 64;
/// Highest power-of-two bit index covered by a distinct bucket group.
///
/// The final octave (bit 40, up to 2^41 - 1 µs, roughly 25 days) is the last
/// distinct group. Larger samples share the final bucket, while exact minimum,
/// maximum, count and sum still record the real duration.
const MAX_MSB: u32 = 40;
/// Number of octave groups from bit 6 through bit 40 inclusive.
const OCTAVES: usize = 35;
/// Total fixed histogram size (about 18 KiB).
const BUCKET_COUNT: usize = EXACT_BUCKETS + OCTAVES * SUB_BUCKETS;

/// A bounded-memory histogram of call latencies.
#[derive(Debug, Clone)]
pub struct LatencyHistogram {
    buckets: Vec<u64>,
    samples: u64,
    min_us: u64,
    max_us: u64,
    sum_us: u128,
}

impl Default for LatencyHistogram {
    fn default() -> Self {
        Self {
            buckets: vec![0; BUCKET_COUNT],
            samples: 0,
            min_us: u64::MAX,
            max_us: 0,
            sum_us: 0,
        }
    }
}

impl LatencyHistogram {
    /// Records one completed call.
    pub fn record(&mut self, latency: Duration) {
        let micros = u64::try_from(latency.as_micros()).unwrap_or(u64::MAX);
        let index = bucket_for(micros);
        self.buckets[index] = self.buckets[index].saturating_add(1);
        self.samples = self.samples.saturating_add(1);
        self.sum_us = self.sum_us.saturating_add(u128::from(micros));
        self.min_us = self.min_us.min(micros);
        self.max_us = self.max_us.max(micros);
    }

    /// Adds every observation from another histogram of the same layout.
    pub fn merge(&mut self, other: &Self) {
        if other.samples == 0 {
            return;
        }
        for (target, source) in self.buckets.iter_mut().zip(&other.buckets) {
            *target = target.saturating_add(*source);
        }
        self.samples = self.samples.saturating_add(other.samples);
        self.min_us = self.min_us.min(other.min_us);
        self.max_us = self.max_us.max(other.max_us);
        self.sum_us = self.sum_us.saturating_add(other.sum_us);
    }

    /// Produces the serialisable summary of the recorded distribution.
    #[must_use]
    pub fn summary(&self) -> LatencySummary {
        if self.samples == 0 {
            return LatencySummary::default();
        }
        let mean_us = (self.sum_us as f64) / (self.samples as f64);
        LatencySummary {
            samples: self.samples,
            min_ms: us_to_ms(self.min_us),
            mean_ms: round_ms(mean_us / 1_000.0),
            p50_ms: self.percentile_ms(50),
            p95_ms: self.percentile_ms(95),
            p99_ms: self.percentile_ms(99),
            max_ms: us_to_ms(self.max_us),
        }
    }

    /// Nearest-rank percentile reported at the bucket's upper edge.
    fn percentile_ms(&self, percentile: u64) -> f64 {
        let rank = (u128::from(self.samples) * u128::from(percentile)).div_ceil(100);
        let mut seen = 0_u128;
        for (index, count) in self.buckets.iter().enumerate() {
            seen = seen.saturating_add(u128::from(*count));
            if seen >= rank.max(1) {
                return us_to_ms(bucket_upper_us(index).min(self.max_us));
            }
        }
        us_to_ms(self.max_us)
    }
}

/// Serialisable latency distribution in milliseconds.
///
/// An empty distribution has zero samples and every value set to zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LatencySummary {
    /// Number of recorded calls.
    pub samples: u64,
    /// Smallest recorded call, milliseconds.
    pub min_ms: f64,
    /// Arithmetic mean, milliseconds.
    pub mean_ms: f64,
    /// Median (nearest rank), milliseconds.
    pub p50_ms: f64,
    /// 95th percentile (nearest rank), milliseconds.
    pub p95_ms: f64,
    /// 99th percentile (nearest rank), milliseconds.
    pub p99_ms: f64,
    /// Largest recorded call, milliseconds.
    pub max_ms: f64,
}

fn bucket_for(micros: u64) -> usize {
    if micros < EXACT_BUCKETS as u64 {
        return usize::try_from(micros).unwrap_or(EXACT_BUCKETS - 1);
    }
    let msb = 63 - micros.leading_zeros();
    if msb > MAX_MSB {
        return BUCKET_COUNT - 1;
    }
    let group = usize::try_from(msb - 6).unwrap_or(0);
    let mantissa = usize::try_from((micros >> (msb - 6)) - 64).unwrap_or(SUB_BUCKETS - 1);
    EXACT_BUCKETS + group * SUB_BUCKETS + mantissa
}

fn bucket_upper_us(index: usize) -> u64 {
    if index < EXACT_BUCKETS {
        return u64::try_from(index).unwrap_or(0);
    }
    let offset = index - EXACT_BUCKETS;
    let group = offset / SUB_BUCKETS;
    let mantissa = offset % SUB_BUCKETS;
    let shift = u32::try_from(group).unwrap_or(MAX_MSB - 6);
    let next = (65_u64 + u64::try_from(mantissa).unwrap_or(0)) << shift;
    next.saturating_sub(1)
}

fn us_to_ms(micros: u64) -> f64 {
    round_ms((micros as f64) / 1_000.0)
}

fn round_ms(value: f64) -> f64 {
    (value * 1_000.0).round() / 1_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_small_samples_produce_exact_percentiles() {
        let mut histogram = LatencyHistogram::default();
        for micros in [50_u64, 10, 30, 20, 40] {
            histogram.record(Duration::from_micros(micros));
        }
        let summary = histogram.summary();
        assert_eq!(summary.samples, 5);
        assert!((summary.min_ms - 0.010).abs() < f64::EPSILON);
        assert!((summary.mean_ms - 0.030).abs() < f64::EPSILON);
        assert!((summary.p50_ms - 0.030).abs() < f64::EPSILON);
        assert!((summary.p95_ms - 0.050).abs() < f64::EPSILON);
        assert!((summary.p99_ms - 0.050).abs() < f64::EPSILON);
        assert!((summary.max_ms - 0.050).abs() < f64::EPSILON);
    }

    #[test]
    fn large_samples_stay_within_bucket_precision() {
        let mut histogram = LatencyHistogram::default();
        for _ in 0..900 {
            histogram.record(Duration::from_micros(1_000));
        }
        for _ in 0..99 {
            histogram.record(Duration::from_micros(100_000));
        }
        histogram.record(Duration::from_micros(1_000_000));

        let summary = histogram.summary();
        assert_eq!(summary.samples, 1_000);
        assert_applicable(summary.p50_ms, 1.0);
        assert_applicable(summary.p95_ms, 100.0);
        assert_applicable(summary.p99_ms, 100.0);
        assert!(
            summary.p50_ms <= summary.p95_ms
                && summary.p95_ms <= summary.p99_ms
                && summary.p99_ms <= summary.max_ms
        );
        assert!((summary.max_ms - 1_000.0).abs() < f64::EPSILON);
        assert!((summary.min_ms - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn merging_histograms_combines_the_full_distribution() {
        let mut first = LatencyHistogram::default();
        let mut second = LatencyHistogram::default();
        for micros in [10_u64, 20, 30] {
            first.record(Duration::from_micros(micros));
        }
        for micros in [40_u64, 50] {
            second.record(Duration::from_micros(micros));
        }
        first.merge(&second);
        let summary = first.summary();
        assert_eq!(summary.samples, 5);
        assert!((summary.mean_ms - 0.030).abs() < f64::EPSILON);
        assert!((summary.p50_ms - 0.030).abs() < f64::EPSILON);
        assert!((summary.p95_ms - 0.050).abs() < f64::EPSILON);
        assert!((summary.min_ms - 0.010).abs() < f64::EPSILON);
        assert!((summary.max_ms - 0.050).abs() < f64::EPSILON);
    }

    #[test]
    fn an_empty_histogram_summarises_to_zeroes() {
        let summary = LatencyHistogram::default().summary();
        assert_eq!(summary, LatencySummary::default());
        assert_eq!(summary.samples, 0);
    }

    #[test]
    fn summary_serialises_with_millisecond_field_names() {
        let mut histogram = LatencyHistogram::default();
        histogram.record(Duration::from_micros(2_500));
        let value = serde_json::to_value(histogram.summary()).expect("serialise");
        assert_eq!(value["samples"], 1);
        assert_eq!(value["min_ms"], 2.5);
        assert_eq!(value["p95_ms"], 2.5);
        assert_eq!(value["max_ms"], 2.5);
    }

    fn assert_applicable(actual: f64, expected: f64) {
        let relative = (actual - expected).abs() / expected;
        assert!(
            relative <= 0.02,
            "percentile {actual} ms differs from {expected} ms by {:.3} %",
            relative * 100.0
        );
    }
}
