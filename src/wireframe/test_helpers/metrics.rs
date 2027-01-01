//! Metrics test helpers for wireframe tests.
//!
//! Provides a thread-local `metrics` recorder so tests can assert bounded
//! counter labels and increments without installing a process-wide recorder.
//! The recorder formats each key as `name{k=v,...}` with labels sorted, so
//! tests can address a sample directly or inspect the full label set.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use metrics::{Counter, Gauge, Histogram, Key, KeyName, Metadata, Recorder, SharedString, Unit};

/// A recorder that captures counter increments by name and labels.
///
/// Counters accumulate in per-key atomics, which makes the recorder safe for
/// concurrent use while keeping each test's thread-local scope isolated.
#[derive(Clone, Default)]
pub(crate) struct RecordingMetrics {
    counters: Arc<Mutex<HashMap<String, Arc<AtomicU64>>>>,
}

impl RecordingMetrics {
    /// Create an empty recorder.
    #[must_use]
    pub(crate) fn new() -> Self { Self::default() }

    /// Run a closure with this recorder active on the current thread.
    pub(crate) fn scope<T>(&self, f: impl FnOnce() -> T) -> T {
        metrics::with_local_recorder(self, f)
    }

    /// Return the accumulated value of a counter with exactly these labels.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// use mxd::wireframe::test_helpers::metrics::RecordingMetrics;
    ///
    /// let metrics = RecordingMetrics::new();
    /// metrics.scope(|| metrics::counter!("demo_total", "error" => "QueueFull").increment(1));
    /// assert_eq!(
    ///     metrics.counter_value("demo_total", &[("error", "QueueFull")]),
    ///     1,
    ///     "QueueFull demo_total counter must equal the single increment"
    /// );
    /// ```
    #[must_use]
    pub(crate) fn counter_value(&self, name: &str, labels: &[(&str, &str)]) -> u64 {
        let key = render_key(name, labels);
        self.lock_counters()
            .get(&key)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Return every captured counter sample, sorted by formatted key.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// use mxd::wireframe::test_helpers::metrics::RecordingMetrics;
    ///
    /// let metrics = RecordingMetrics::new();
    /// metrics.scope(|| metrics::counter!("demo_total", "error" => "QueueFull").increment(2));
    /// assert_eq!(
    ///     metrics.counter_entries(),
    ///     vec![("demo_total{error=QueueFull}".to_owned(), 2)],
    ///     "captured sample must be demo_total{{error=QueueFull}} with value 2"
    /// );
    /// ```
    #[must_use]
    pub(crate) fn counter_entries(&self) -> Vec<(String, u64)> {
        let counters = self.lock_counters();
        let mut entries: Vec<(String, u64)> = counters
            .iter()
            .map(|(key, counter)| (key.clone(), counter.load(Ordering::Relaxed)))
            .collect();
        entries.sort_by(|(left, _), (right, _)| left.cmp(right));
        entries
    }

    fn lock_counters(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicU64>>> {
        match self.counters.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn counter_for(&self, key: &Key) -> Arc<AtomicU64> {
        let rendered = render_metric_key(key);
        let mut counters = self.lock_counters();
        Arc::clone(counters.entry(rendered).or_default())
    }
}

impl Recorder for RecordingMetrics {
    fn describe_counter(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

    fn describe_gauge(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

    fn describe_histogram(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

    fn register_counter(&self, key: &Key, _: &Metadata<'_>) -> Counter {
        Counter::from_arc(self.counter_for(key))
    }

    fn register_gauge(&self, _: &Key, _: &Metadata<'_>) -> Gauge { Gauge::noop() }

    fn register_histogram(&self, _: &Key, _: &Metadata<'_>) -> Histogram { Histogram::noop() }
}

fn render_key(name: &str, labels: &[(&str, &str)]) -> String {
    let mut labels: Vec<(&str, &str)> = labels.to_vec();
    labels.sort_unstable();
    if labels.is_empty() {
        return name.to_owned();
    }
    let rendered = labels
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(",");
    format!("{name}{{{rendered}}}")
}

fn render_metric_key(key: &Key) -> String {
    let labels: Vec<(&str, &str)> = key
        .labels()
        .map(|label| (label.key(), label.value()))
        .collect();
    render_key(key.name(), &labels)
}
