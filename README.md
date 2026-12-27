# cmlm

<!-- ccid:security:begin (rendered by ccid render; do not edit by hand) -->
**Security and dependencies:** watched by Renovate (with OSV vulnerability alerts); an update is merged only when its tests pass. See the [security policy](SECURITY.md).
<!-- ccid:security:end -->

The mail metrics family, deployed through nixmail. The program is in Rust (`src/`); the Python original (`tools/`, `packages.<system>.cmlm`) stays until the deployment has switched.

## `cmlm-metrics-apply`

Declares the metrics settings of a Stalwart server (registry singleton `x:Metrics`): the Prometheus endpoint `/metrics/prometheus` on, Basic auth user `metrics` with the given password, and an include list of metric types. It sets the object when it differs, runs ReloadSettings after a change, and reloads whenever the endpoint does not answer 200 to the metrics user. Prints `metrics: unchanged`, `metrics: updated` or `metrics: reloaded`, never a secret; exit 1 on any error.

| Variable | Meaning |
|---|---|
| `STALWART_URL` | base URL of the server, no default |
| `STALWART_CA` | CA file to trust, default `/ca/ca.crt` |
| `STALWART_RECOVERY_ADMIN` | admin credential `user:password` |
| `METRICS_PASSWORD` | password of the metrics user |

The Rust program signs in at `/.well-known/jmap` of `STALWART_URL` and keeps every request on that address, whatever public name the session states. An empty `STALWART_CA` means the system's certificate authorities. Plain `http` is accepted only for a loopback address. When the settings are as declared and the endpoint still answers 401 after a reload, the password has changed: the Rust program writes it (the Python program fails there on every run). The wording of connection and TLS errors differs from the Python program's tracebacks.

## Build, test, release

`cargo test` (the decisions against a stub), `cargo clippy --all-targets -- -D warnings`. A release (dispatched on main) publishes one static binary per program and `SHA256SUMS`; the version is the one in `Cargo.toml`.

Until the Python program leaves: `tests/metrics-apply.test.py` (flake check `tool-tests`), `equivalence/run.py` (both programs against a local fake server; needs python3, openssl, `cargo build`) and `equivalence/real.py` (the same against a throwaway Stalwart, see its first lines).

## License

`LGPL-3.0-only WITH LGPL-3.0-linking-exception`; see `LICENSE`.
