# Data Export receipt of Instagram and Threads

How Platform's Edge delivers a Data Export that the user uploaded to `ratatoskr-instagram` or `ratatoskr-threads`. The
strings are constants of the `data_export_receipt` module of `ratatoskr-social-contracts`. The headers and the check of
the capability document are shared with the [AI archives](fleet-message-contracts.md#ai-archive-receipt).

## Request

Edge sends `POST /v1/data-exports` to the loopback listener of the service.

- The body is one ZIP file. `Content-Type` is exactly `application/zip`, without parameters.
- An archive has at most 536,870,912 bytes (512 MiB).
- Edge states these claims. The service checks the digest and the size against the bytes that it received.

| Header | Value |
|---|---|
| `x-ratatoskr-user-id` | UUID of the user who owns the archive |
| `x-ratatoskr-operation-id` | UUID of the operation |
| `x-ratatoskr-archive-sha256` | 64 lowercase hexadecimal characters |
| `x-ratatoskr-archive-byte-size` | A decimal integer above zero |
| `x-correlation-id` | 1 to 200 characters |

## Answer

- `202` with an empty body means that three things are stored: the bytes, the binding of the operation to them, and the
  pending work. The import runs after the answer.
- The same archive under another operation is `202` too. That operation gets a terminal report of its own.
- A `4xx` ends the operation, except `401`, `407`, `408` and `429`.
- Every refusal is `application/json` with an `ErrorEnvelope` that has a non-empty code. Edge replaces anything else with
  `502` `edge.upstream_invalid_response`, so a `4xx` in another form does not end the operation.

## Operation

- The kind of the operation is `social_export.import`.
- A finished import has the `result_kind` `social_export.import` and the target `data_export:<uuid>`, the identity of
  the data export at the service.

## Capability document

`GET /v1/capabilities` answers `{"service":"instagram","capabilities":["social_export.receipt"]}`, or the same with
`threads`. The check passes only for the expected service and only when the capability is listed. Further capabilities and
members are tolerated. A document with `ai_archive.receipt` does not count here.

Tests: `crates/social-contracts/tests/data_export_receipt.rs`.
