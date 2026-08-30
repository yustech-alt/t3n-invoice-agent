# z-invoice-approval — TEE Contract

The confidential-compute half of the T3N Invoice Approval Agent. Runs inside
a Terminal 3 TEE and does the actual enforcement + payment execution that
`agent.ts` (in the sibling `t3n-invoice-agent` project) currently stubs out.

Adapted from Terminal3's own reference contract
([z-tenant-flight](https://github.com/Terminal-3/z-tenant-flight)) — same WIT
world shape, same `host:interfaces/*` capability pattern, swapped from
Duffel flight booking to Stripe test-mode invoice payment.

## What it does

Two exported functions:

| Function | What it does |
|---|---|
| `review-invoice` | Pure threshold check, no outbound calls. Returns `{ approved, reason }`. |
| `approve-payment` | Re-checks the threshold itself, then calls Stripe's test-mode PaymentIntents API. Refuses to run at all if the amount is at/above the limit — never trust a caller's claim that `review-invoice` already passed. |

The auto-approve limit is a single constant (`AUTO_APPROVE_LIMIT` in
`src/lib.rs`, currently `1000.0`) checked in **both** functions, so it can't
be bypassed by skipping straight to `approve-payment`.

## Prerequisites

```bash
rustc --version   # need a recent toolchain — this was written against 1.98
cargo --version
rustup target add wasm32-wasip2
```

## Build

```bash
cargo build --target wasm32-wasip2 --release
```

The WASM artefact will be at `target/wasm32-wasip2/release/z_invoice_approval.wasm`.

## Test (native, before touching WASM)

```bash
cargo test --lib
```

This runs the threshold-logic tests in `src/review.rs` and `src/payment.rs`
without needing a TEE session — good first check if the build fails.

## Seed the Stripe test key

Before the contract can call `approve-payment`, the tenant SDK must create
the `secrets` KV map and write a Stripe **test-mode** secret key
(`sk_test_...`, from your own Stripe dashboard, or a T3N-provided test key if
one is issued as part of the sandbox):

```
z_sdk.kv("secrets").set("stripe_secret_key", "sk_test_your_key_here")
```

(See `docs.terminal3.io/developers/adk/tips/seed-api-key` for the exact
tenant SDK call — the general "seed a secret into the KV map" pattern is
documented there.)

## Register and invoke

Follow the T3N ADK walkthrough steps 3 and 4 (register-contract, invoke-contract)
against this built `.wasm` file and `manifest.json`. Once registered, wire the
real calls into `agent.ts`'s `resolveVendorDid` / `executePayment` stubs by
replacing the `TODO` blocks with a `t3n.invoke("review-invoice", ...)` /
`t3n.invoke("approve-payment", ...)` call using the registered contract name.

## Known limitations

- Built and unit-tested against the WIT shape only — not yet compiled,
  registered, or invoked end-to-end (no Rust/WASM toolchain was available
  in the environment this was drafted in). Expect to iterate on compile
  errors against the exact current `wit-bindgen` / host-interface versions
  when you build this for real.
- Amount-to-minor-units conversion in `payment.rs` assumes 2-decimal
  currencies (USD, EUR, etc.) — doesn't yet handle zero-decimal currencies
  like JPY.
- Uses Stripe's `pm_card_visa` test-mode token to auto-confirm without
  Stripe Elements — test-mode only, would need a real payment method flow
  for production.
