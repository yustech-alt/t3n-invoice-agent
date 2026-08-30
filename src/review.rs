//! review_invoice: pure threshold decision, no outbound calls.
//!
//! This is the actual enforcement point of the whole agent: it runs inside
//! the enclave, so the auto-approve limit can't be bypassed by a compromised
//! or misbehaving agent claiming an invoice was already reviewed elsewhere.

use crate::AUTO_APPROVE_LIMIT;

#[derive(serde::Deserialize)]
pub struct ReviewInvoiceReq {
    pub invoice_id: String,
    pub vendor_did: String,
    pub amount: f64,
    pub currency: String,
}

#[derive(serde::Serialize)]
pub struct ReviewInvoiceResp {
    pub invoice_id: String,
    pub approved: bool,
    pub reason: String,
}

/// Entry point called from `lib.rs`. `input` is the raw JSON bytes from the
/// node's `generic-input.input` field.
pub fn review_invoice(input: &[u8]) -> Result<Vec<u8>, String> {
    let req: ReviewInvoiceReq = serde_json::from_slice(input)
        .map_err(|e| alloc::format!("review-invoice: bad input: {e}"))?;

    let (approved, reason) = if req.amount >= AUTO_APPROVE_LIMIT {
        (
            false,
            alloc::format!(
                "amount {} {} is at or above the auto-approve limit of {} — flagged for human review",
                req.amount, req.currency, AUTO_APPROVE_LIMIT
            ),
        )
    } else {
        (
            true,
            alloc::format!(
                "amount {} {} is under the auto-approve limit of {}",
                req.amount, req.currency, AUTO_APPROVE_LIMIT
            ),
        )
    };

    #[cfg(target_arch = "wasm32")]
    {
        let _ = crate::host::interfaces::logging::info(&alloc::format!(
            "review-invoice {}: approved={approved}",
            req.invoice_id
        ));
    }

    let resp = ReviewInvoiceResp {
        invoice_id: req.invoice_id,
        approved,
        reason,
    };

    serde_json::to_vec(&resp).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_limit_is_approved() {
        let input = serde_json::to_vec(&serde_json::json!({
            "invoice_id": "INV-1042",
            "vendor_did": "did:t3n:mock-vendor",
            "amount": 480.0,
            "currency": "USD",
        }))
        .unwrap();
        let out = review_invoice(&input).unwrap();
        let resp: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(resp["approved"], true);
    }

    #[test]
    fn at_limit_is_rejected() {
        let input = serde_json::to_vec(&serde_json::json!({
            "invoice_id": "INV-1044",
            "vendor_did": "did:t3n:mock-vendor",
            "amount": 2150.0,
            "currency": "USD",
        }))
        .unwrap();
        let out = review_invoice(&input).unwrap();
        let resp: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(resp["approved"], false);
    }

    #[test]
    fn bad_input_returns_err() {
        let result = review_invoice(b"not json");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("bad input"));
    }
}
