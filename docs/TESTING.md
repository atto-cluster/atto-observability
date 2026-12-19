# Testing

This repo is qualified by a Rust contract model plus an Atto fixture, per
the mandatory language policy in README.md: Rust and Atto are the only
implementation and testing languages, negative cases are required, skipped
cases never count as passing, and runs record exact revisions and outcomes.

## How to run

```bash
cargo test --all-targets
```

The CI contract workflow (`.github/workflows/contract.yml`) runs the same
command on every push and pull request.

## Rust contract model — `tests/model.rs`

A std-only model of the observability contract: metric identity, counter
monotonicity, span well-formedness and cardinality caps. Each rule
carries a positive and a negative case:

- `metrics_carry_identity` — a sample without name and labels is noise.
- `counters_never_decrease` — a reset is a new series.
- `spans_form_a_wellformed_tree` — parent or root, never orphaned.
- `cardinality_is_capped` — unbounded label growth is rejected.

Seeded tests use a deterministic LCG so a failure is replayable from the
same seed.

## Atto fixture — `atto/observability.atto`

The same rules expressed in Atto. Marked NOT_EXECUTED: the Atto backend
for this repo is not yet verified, so the fixture is a written contract,
not a passing test, until a backend runs it. Outcomes will be recorded
here with the exact revision.

## Qualification areas

Derived from the README mission: metrics, tracing and health reporting
for the cluster. Covered today by the metric and span cases; health
probe semantics (liveness vs readiness) are tracked as an issue.