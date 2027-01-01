//! Tracing test helpers for wireframe tests.
//!
//! Provides a tiny capture harness so tests can assert structured fields from
//! `tracing` events without adding external dependencies.

use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, Mutex, OnceLock},
};

use tracing::{
    Event,
    Level,
    Metadata,
    Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};

/// A subscriber that records every event it sees, for tests that assert an
/// absence or a sequence rather than a single event.
///
/// [`capture_single_event`] covers the common case. This type is exposed for
/// the rarer assertion that *no* event was emitted, which a single-event
/// helper cannot express: it would fail for the wrong reason.
#[derive(Clone)]
pub(crate) struct RecordingSubscriber {
    events: Arc<Mutex<Vec<RecordedEvent>>>,
}

impl Default for RecordingSubscriber {
    /// Create an empty recording subscriber after pinning one live dispatcher.
    ///
    /// `tracing` recomputes its global maximum level and callsite interest
    /// from the currently registered dispatchers whenever a `Dispatch` is
    /// created. With tests running concurrently, a thread registering a
    /// callsite can observe only its own short-lived dispatcher (or its own
    /// thread with no default while another thread's dispatcher is the sole
    /// registered one), so a callsite can be cached as uninterested or the
    /// global maximum can fall below `WARN`. Keeping one dispatcher alive for
    /// the lifetime of the test binary prevents that cache from being lowered
    /// beneath the per-test thread-local capture.
    fn default() -> Self {
        pin_global_max_level();
        Self::empty()
    }
}

impl RecordingSubscriber {
    fn empty() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Remove and return the events recorded so far.
    ///
    /// Taking rather than borrowing keeps the shared state empty for a later
    /// assertion in the same test.
    pub(crate) fn take_events(&self) -> Vec<RecordedEvent> {
        let mut guard = match self.events.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        std::mem::take(&mut *guard)
    }
}

/// Captured tracing event fields for wireframe tests.
///
/// # Examples
/// ```ignore
/// use mxd::wireframe::test_helpers::tracing::capture_single_event;
///
/// let event = capture_single_event(|| tracing::warn!(error_code = 1, "oops"));
/// assert_eq!(event.field("error_code"), Some("1"));
/// ```
#[derive(Debug)]
pub(crate) struct RecordedEvent {
    level: Level,
    fields: HashMap<String, String>,
    message: Option<String>,
}

impl RecordedEvent {
    /// Return the captured event level.
    ///
    /// # Examples
    /// ```ignore
    /// use tracing::Level;
    /// use mxd::wireframe::test_helpers::tracing::capture_single_event;
    ///
    /// let event = capture_single_event(|| tracing::warn!("oops"));
    /// assert_eq!(event.level(), Level::WARN);
    /// ```
    pub(crate) const fn level(&self) -> Level { self.level }

    /// Return a captured field value by name.
    ///
    /// # Examples
    /// ```ignore
    /// use mxd::wireframe::test_helpers::tracing::capture_single_event;
    ///
    /// let event = capture_single_event(|| tracing::warn!(error_code = 7, "oops"));
    /// assert_eq!(event.field("error_code"), Some("7"));
    /// ```
    pub(crate) fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }

    /// Return the captured message, if present.
    ///
    /// # Examples
    /// ```ignore
    /// use mxd::wireframe::test_helpers::tracing::capture_single_event;
    ///
    /// let event = capture_single_event(|| tracing::warn!("oops"));
    /// assert_eq!(event.message(), Some("oops"));
    /// ```
    pub(crate) fn message(&self) -> Option<&str> { self.message.as_deref() }

    /// Return the sorted names of every captured field.
    ///
    /// # Examples
    /// ```ignore
    /// use mxd::wireframe::test_helpers::tracing::capture_single_event;
    ///
    /// let event = capture_single_event(|| tracing::warn!(b = 2, a = 1, "oops"));
    /// assert_eq!(
    ///     event.field_names(),
    ///     vec!["a", "b"],
    ///     "captured field names must be sorted and exclude the separately stored message"
    /// );
    /// ```
    pub(crate) fn field_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.fields.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
}

#[derive(Default)]
struct FieldRecorder {
    fields: HashMap<String, String>,
    message: Option<String>,
}

impl FieldRecorder {
    fn record_value(&mut self, field: &Field, value: String) {
        if field.name() == "message" {
            self.message = Some(value);
        } else {
            self.fields.insert(field.name().to_owned(), value);
        }
    }
}

impl Visit for FieldRecorder {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_value(field, format!("{value:?}"));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.record_value(field, value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.record_value(field, value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.record_value(field, value.to_string());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.record_value(field, value.to_owned());
    }
}

impl Subscriber for RecordingSubscriber {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool { true }

    fn new_span(&self, _attrs: &Attributes<'_>) -> Id { Id::from_u64(1) }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut recorder = FieldRecorder::default();
        event.record(&mut recorder);
        let record = RecordedEvent {
            level: *event.metadata().level(),
            fields: recorder.fields,
            message: recorder.message,
        };
        let mut guard = match self.events.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.push(record);
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// Hold one dispatcher for the lifetime of the test process.
///
/// The pinned subscriber is never installed as a thread default; it only
/// supplies a stable, always-interested callsite registration and a `TRACE`
/// maximum level hint while per-test dispatchers come and go.
fn pin_global_max_level() {
    static PINNED: OnceLock<tracing::Dispatch> = OnceLock::new();
    let _ = PINNED.get_or_init(|| tracing::Dispatch::new(RecordingSubscriber::empty()));
}

/// Capture a single `tracing` event emitted by the provided closure.
///
/// # Examples
/// ```ignore
/// use tracing::Level;
/// use mxd::wireframe::test_helpers::tracing::capture_single_event;
///
/// let event = capture_single_event(|| tracing::warn!(error_code = 1, "oops"));
/// assert_eq!(event.level(), Level::WARN);
/// ```
pub(crate) fn capture_single_event(f: impl FnOnce()) -> RecordedEvent {
    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());

    tracing::dispatcher::with_default(&dispatch, f);

    let mut events = subscriber.take_events();
    assert_eq!(events.len(), 1, "expected exactly one tracing event");
    events.remove(0)
}
