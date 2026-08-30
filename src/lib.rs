//! z-invoice-approval v0.1.0 — Invoice review + scoped Stripe test-mode payment.
//!
//!   - `review-invoice`:  pure threshold logic, no outbound calls. Enforces
//!     the auto-approve limit *inside the enclave* so it can't be bypassed
//!     by whatever the calling agent claims.
//!   - `approve-payment`: calls Stripe's test-mode PaymentIntents API via the
//!     host's `http` interface. Re-checks the threshold itself before
//!     spending any credits — never trust a "review-invoice already said
//!     yes" claim from the caller.
//!
//! The Stripe secret key is read from the z: KV map `secrets` (key:
//! `stripe_secret_key`), created and populated by the tenant SDK before the
//! contract runs — same pattern as Terminal3's z-tenant-flight reference
//! contract.
//!
//! # Host-capability requirements
//!
//! Declare in manifest:
//! ```json
//! {
//!   "host_capabilities": ["kv_store", "logging", "tenant_context", "http"]
//! }
//! ```
//!
//! # Setup
//!
//! Before first use, the tenant SDK must create the `secrets` KV map and
//! write the Stripe test secret key:
//! ```text
//! z_sdk.kv("secrets").set("stripe_secret_key", "sk_test_your_key_here")
//! ```
#![warn(clippy::style, missing_debug_implementations)]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

extern crate alloc;

pub const CONTRACT_VERSION: &str = "0.1.0";

wit_bindgen::generate!({
    world: "invoice-approval",
    path: "wit",
    additional_derives: [
        serde::Deserialize,
        serde::Serialize,
    ],
    generate_all,
});

mod payment;
mod review;

/// Invoices at or above this amount (in the invoice's stated currency) are
/// never auto-approved, regardless of caller input. This is the one number
/// most teams will want to tune — kept as a single constant, checked in two
/// places (review-invoice and approve-payment) so it can't be bypassed by
/// skipping straight to approve-payment.
pub const AUTO_APPROVE_LIMIT: f64 = 1000.0;

struct Component;

#[cfg(target_arch = "wasm32")]
impl exports::z::invoice_approval::contracts::Guest for Component {
    fn review_invoice(
        req: exports::z::invoice_approval::contracts::GenericInput,
    ) -> Result<alloc::vec::Vec<u8>, alloc::string::String> {
        let input = req.input.ok_or("review-invoice: missing input")?;
        review::review_invoice(&input)
    }

    fn approve_payment(
        req: exports::z::invoice_approval::contracts::GenericInput,
    ) -> Result<alloc::vec::Vec<u8>, alloc::string::String> {
        let input = req.input.ok_or("approve-payment: missing input")?;
        payment::approve_payment(&input)
    }
}

#[cfg(target_arch = "wasm32")]
export!(Component);

#[cfg(test)]
mod tests {
    use super::CONTRACT_VERSION;

    #[test]
    fn contract_version_is_semver() {
        let parts: Vec<&str> = CONTRACT_VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "CONTRACT_VERSION must be MAJOR.MINOR.PATCH");
        for part in parts {
            assert!(part.parse::<u32>().is_ok(), "each part must be a number");
        }
    }
}
