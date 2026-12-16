# cmlm

<!-- ccid:security:begin (rendered by ccid render; do not edit by hand) -->
**Security and dependencies:** watched by Renovate (with OSV vulnerability alerts); an update is merged only when its tests pass. See the [security policy](SECURITY.md).
<!-- ccid:security:end -->

The mail metrics family. Stdlib-only Python 3, deployed through nixmail (`packages.<system>.cmlm`).

## `cmlm-metrics-apply`

Declares the metrics settings of a Stalwart server (registry singleton `x:Metrics`): the Prometheus endpoint `/metrics/prometheus` on, Basic auth user `metrics` with the given password, and an include list of metric types. It sets the object when it differs, runs ReloadSettings after a change, and reloads whenever the endpoint does not answer 200 to the metrics user. Prints `metrics: unchanged`, `metrics: updated` or `metrics: reloaded`, never a secret; exit 1 on any error.

| Variable | Meaning |
|---|---|
| `STALWART_URL` | base URL of the server, no default |
| `STALWART_CA` | CA file to trust, default `/ca/ca.crt` |
| `STALWART_RECOVERY_ADMIN` | admin credential `user:password` |
| `METRICS_PASSWORD` | password of the metrics user |

## Tests

`tests/metrics-apply.test.py`, offline, with a stub of the server; flake check `tool-tests`.

## License

LGPL-3.0-or-later (`COPYING.LESSER`, `COPYING`).
