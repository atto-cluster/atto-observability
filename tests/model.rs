//! Contract model for observability: trace propagation, deterministic
//! sampling, redaction and bounded buffers.
//!
//! Models the design constraints in README.md: trace context, metrics,
//! structured logs, topology, mailbox pressure and deployment events.
//! Trace context crosses runtime boundaries; sampling decisions are
//! deterministic from the trace id so every boundary agrees; secrets are
//! redacted from structured logs; metric buffers are bounded and count
//! their drops.
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq, Clone)]
struct TraceCtx {
    trace_id: u64,
    span: u64,
    parent: Option<u64>,
    sampled: bool,
}

/// Enter a span under a trace. A missing trace id starts a new one.
/// Sampling is deterministic: a trace is sampled iff `trace_id % rate == 0`
/// — the same decision at every boundary, with no coordination.
fn enter(trace_id: Option<u64>, span: u64, parent: Option<u64>, rate: u64) -> TraceCtx {
    let trace_id = trace_id.unwrap_or(span.wrapping_mul(0x9e3779b97f4a7c15) | 1);
    TraceCtx {
        trace_id,
        span,
        parent,
        sampled: rate > 0 && trace_id % rate == 0,
    }
}

/// Redact structured-log fields: any field named in the secret set has its
/// value replaced. Redaction is by field name, and unknown fields pass.
fn redact(fields: &BTreeMap<String, String>, secrets: &[&str]) -> BTreeMap<String, String> {
    fields
        .iter()
        .map(|(k, v)| {
            if secrets.contains(&k.as_str()) {
                (k.clone(), "[redacted]".to_string())
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect()
}

/// A bounded metric buffer. Overflow drops the oldest entry and counts the
/// drop — evidence of loss, never silent loss.
struct Buffer {
    cap: usize,
    items: Vec<u64>,
    dropped: u64,
}

impl Buffer {
    fn new(cap: usize) -> Buffer {
        Buffer { cap, items: Vec::new(), dropped: 0 }
    }
    fn push(&mut self, v: u64) {
        if self.items.len() >= self.cap {
            self.items.remove(0);
            self.dropped += 1;
        }
        self.items.push(v);
    }
    fn items(&self) -> &[u64] {
        &self.items
    }
    fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[test]
fn trace_context_propagates_and_sampling_is_deterministic() {
    // A root span starts a trace; child spans carry the same trace id and
    // the parent link — context crosses the boundary.
    let root = enter(None, 1, None, 4);
    let child = enter(Some(root.trace_id), 2, Some(root.span), 4);
    let grandchild = enter(Some(child.trace_id), 3, Some(child.span), 4);
    assert_eq!(root.trace_id, child.trace_id);
    assert_eq!(child.trace_id, grandchild.trace_id);
    assert_eq!(child.parent, Some(root.span));
    assert_eq!(grandchild.parent, Some(child.span));

    // Sampling is a pure function of the trace id: every boundary that
    // computes it independently reaches the same decision.
    for trace_id in 0..200u64 {
        let a = enter(Some(trace_id), 1, None, 8);
        let b = enter(Some(trace_id), 99, Some(1), 8); // different span, same trace
        assert_eq!(a.sampled, b.sampled, "sampling must agree for trace {trace_id}");
        assert_eq!(a.sampled, trace_id % 8 == 0);
    }
    // rate 0 never samples rather than panicking on a modulo by zero.
    assert!(!enter(Some(7), 1, None, 0).sampled);
}

#[test]
fn redaction_hides_secret_fields_and_keeps_the_rest() {
    let fields: BTreeMap<String, String> = [
        ("actor".to_string(), "orders".to_string()),
        ("password".to_string(), "hunter2".to_string()),
        ("api_key".to_string(), "k-99".to_string()),
        ("region".to_string(), "eu".to_string()),
    ]
    .into_iter()
    .collect();
    let out = redact(&fields, &["password", "api_key"]);
    assert_eq!(out["password"], "[redacted]");
    assert_eq!(out["api_key"], "[redacted]");
    assert_eq!(out["actor"], "orders"); // untouched
    assert_eq!(out["region"], "eu");
    // No secret set: nothing redacted. Empty set is not a wildcard.
    let out2 = redact(&fields, &[]);
    assert_eq!(out2, fields);
}

#[test]
fn bounded_buffers_drop_oldest_and_count_drops() {
    let mut b = Buffer::new(3);
    b.push(1);
    b.push(2);
    b.push(3);
    assert_eq!(b.items(), &[1, 2, 3]);
    assert_eq!(b.dropped(), 0);
    // Overflow: the oldest entry is dropped and the drop is counted.
    b.push(4);
    assert_eq!(b.items(), &[2, 3, 4]);
    assert_eq!(b.dropped(), 1);
    b.push(5);
    b.push(6);
    assert_eq!(b.items(), &[4, 5, 6]);
    assert_eq!(b.dropped(), 3);
    // Capacity is a hard bound: the buffer never exceeds it.
    assert!(b.items().len() <= 3);
}