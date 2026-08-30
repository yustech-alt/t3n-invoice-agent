//! approve_payment: calls Stripe's test-mode PaymentIntents API.
//!
//! Re-checks the auto-approve threshold itself before spending anything —
//! this contract is never safe to call on the assumption that
//! review-invoice already approved elsewhere, since that check happens in
//! a different call and could be skipped by a misbehaving caller.

use crate::AUTO_APPROVE_LIMIT;

#[derive(serde::Deserialize)]
pub struct ApprovePaymentReq {
    pub invoice_id: String,
    pub vendor_did: String,
    pub amount: f64,
    pub currency: String,
}

#[derive(serde::Serialize)]
pub struct ApprovePaymentResp {
    pub invoice_id: String,
    pub payment_intent_id: String,
    pub status: String,
}

const STRIPE_BASE: &str = "https://api.stripe.com/v1";

/// Entry point called from `lib.rs`. `input` is the raw JSON bytes from the
/// node's `generic-input.input` field.
pub fn approve_payment(input: &[u8]) -> Result<Vec<u8>, String> {
    let req: ApprovePaymentReq = serde_json::from_slice(input)
        .map_err(|e| alloc::format!("approve-payment: bad input: {e}"))?;

    // Hard stop: never spend on an invoice at or above the limit, even if
    // the caller skipped review-invoice or lied about having checked it.
    if req.amount >= AUTO_APPROVE_LIMIT {
        return Err(alloc::format!(
            "refusing to pay invoice {}: amount {} {} is at or above the auto-approve limit of {}",
            req.invoice_id, req.amount, req.currency, AUTO_APPROVE_LIMIT
        ));
    }

    #[cfg(target_arch = "wasm32")]
    {
        let resp = approve_payment_wasm(req)?;
        serde_json::to_vec(&resp).map_err(|e| e.to_string())
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = req;
        Err("approve_payment is only implemented on the wasm32 target".to_string())
    }
}

#[cfg(target_arch = "wasm32")]
use crate::host::{
    interfaces::{http as http_iface, kv_store, logging},
    tenant::tenant_context,
};

#[cfg(target_arch = "wasm32")]
fn approve_payment_wasm(req: ApprovePaymentReq) -> Result<ApprovePaymentResp, String> {
    let api_key = get_api_key()?;

    // Stripe expects the amount in the smallest currency unit (e.g. cents).
    // This demo assumes 2-decimal currencies (USD, EUR, etc.) — adjust for
    // zero-decimal currencies (e.g. JPY) if you extend this.
    let amount_minor_units = (req.amount * 100.0).round() as i64;

    // pm_card_visa is a Stripe TEST-MODE-ONLY payment method token that
    // auto-confirms without needing Stripe Elements or a real card — fine
    // for this demo, not usable in live mode.
    let form_body = alloc::format!(
        "amount={amount}&currency={currency}&payment_method=pm_card_visa&confirm=true&automatic_payment_methods[enabled]=true&automatic_payment_methods[allow_redirects]=never&description={desc}",
        amount = amount_minor_units,
        currency = urlencode(&req.currency.to_lowercase()),
        desc = urlencode(&alloc::format!("Invoice {} — vendor {}", req.invoice_id, req.vendor_did)),
    );

    let _ = logging::info(&alloc::format!(
        "Calling Stripe POST /payment_intents for invoice {}",
        req.invoice_id
    ));

    let resp = http_iface::call(&http_iface::Request {
        method: http_iface::Verb::Post,
        url: alloc::format!("{STRIPE_BASE}/payment_intents"),
        headers: Some(stripe_headers(&api_key)),
        payload: Some(form_body.into_bytes()),
    })
    .map_err(|e| alloc::format!("stripe payment-intent: {e}"))?;

    if resp.code != 200 && resp.code != 201 {
        let body = alloc::string::String::from_utf8_lossy(&resp.payload);
        let _ = logging::error(&alloc::format!(
            "Stripe create-payment-intent HTTP {}: {body}",
            resp.code
        ));
        return Err(alloc::format!(
            "Stripe payment failed: HTTP {} — {body}",
            resp.code
        ));
    }

    let payload: serde_json::Value =
        serde_json::from_slice(&resp.payload).map_err(|e| e.to_string())?;

    let payment_intent_id = payload["id"]
        .as_str()
        .ok_or("Stripe response missing id")?
        .to_string();
    let status = payload["status"]
        .as_str()
        .ok_or("Stripe response missing status")?
        .to_string();

    let _ = logging::info(&alloc::format!(
        "Stripe payment intent created: id={payment_intent_id} status={status}"
    ));

    Ok(ApprovePaymentResp {
        invoice_id: req.invoice_id,
        payment_intent_id,
        status,
    })
}

#[cfg(target_arch = "wasm32")]
fn get_api_key() -> Result<alloc::string::String, alloc::string::String> {
    let tid = tenant_context::tenant_did();
    let map_name = alloc::format!("z:{}:secrets", hex::encode(&tid));
    let bytes = kv_store::get(&map_name, b"stripe_secret_key")
        .map_err(|e| alloc::format!("kv read: {e}"))?
        .ok_or("stripe_secret_key not found in z:<tid>:secrets — populate it via the tenant SDK before use")?;
    alloc::string::String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
fn stripe_headers(
    api_key: &str,
) -> alloc::vec::Vec<(alloc::string::String, alloc::string::String)> {
    alloc::vec![
        (
            "Authorization".to_string(),
            alloc::format!("Bearer {api_key}"),
        ),
        (
            "Content-Type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        ),
    ]
}

/// Minimal URL-encoding for the handful of characters that show up in
/// currency codes and free-text descriptions here. Not a general-purpose
/// encoder — extend if you add fields with a wider character set.
#[cfg(target_arch = "wasm32")]
fn urlencode(s: &str) -> alloc::string::String {
    let mut out = alloc::string::String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&alloc::format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_input_returns_err() {
        let result = approve_payment(b"not json");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("bad input"));
    }

    #[test]
    fn at_limit_is_refused_before_any_network_call() {
        let input = serde_json::to_vec(&serde_json::json!({
            "invoice_id": "INV-1044",
            "vendor_did": "did:t3n:mock-vendor",
            "amount": 2150.0,
            "currency": "USD",
        }))
        .unwrap();
        let result = approve_payment(&input);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("refusing to pay"));
    }
}
