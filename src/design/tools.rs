use super::transaction::tx_detail_body;
use super::*;
use axum::http::StatusCode;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolForm {
    Address,
    KeyImage,
    Decode,
    Prove,
    Raw,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolField {
    AddressInput,
    KeyImage,
    DecodeTx,
    DecodeAddress,
    DecodeViewKey,
    ProveTx,
    ProveAddress,
    ProveTxKey,
    RawTx,
}

pub struct ToolError {
    form: ToolForm,
    field: Option<ToolField>,
    message: String,
}

impl ToolError {
    pub fn at_field(form: ToolForm, field: ToolField, message: impl Into<String>) -> Self {
        Self {
            form,
            field: Some(field),
            message: message.into(),
        }
    }

    pub fn on_form(form: ToolForm, message: impl Into<String>) -> Self {
        Self {
            form,
            field: None,
            message: message.into(),
        }
    }

    pub fn field_message(&self, field: ToolField) -> Option<&str> {
        (self.field == Some(field)).then_some(self.message.as_str())
    }

    pub fn form_message(&self, form: ToolForm) -> Option<&str> {
        (self.form == form && self.field.is_none()).then_some(self.message.as_str())
    }
}

#[derive(Default)]
pub struct ToolValues {
    pub address: String,
    pub key_image: String,
    pub decode_tx: String,
    pub decode_address: String,
    pub prove_tx: String,
    pub prove_address: String,
    pub raw_tx: String,
}

pub fn tools_page(network: Option<Node>, prefill_tx: Option<&str>) -> HtmlPage {
    let tx = prefill_tx.unwrap_or("");
    let values = ToolValues {
        decode_tx: tx.to_string(),
        prove_tx: tx.to_string(),
        ..Default::default()
    };
    HtmlPage::ok(tools_markup(network, &values, None))
}

pub fn tools_error_page(
    status: StatusCode,
    network: Option<Node>,
    values: &ToolValues,
    error: &ToolError,
) -> HtmlPage {
    HtmlPage::status(status, tools_markup(network, values, Some(error)))
}

fn tools_markup(network: Option<Node>, values: &ToolValues, error: Option<&ToolError>) -> Html {
    let decode_tx_error = error.and_then(|e| e.field_message(ToolField::DecodeTx));
    let decode_address_error = error.and_then(|e| e.field_message(ToolField::DecodeAddress));
    let decode_viewkey_error = error.and_then(|e| e.field_message(ToolField::DecodeViewKey));
    let decode_form_error = error.and_then(|e| e.form_message(ToolForm::Decode));
    let prove_tx_error = error.and_then(|e| e.field_message(ToolField::ProveTx));
    let prove_address_error = error.and_then(|e| e.field_message(ToolField::ProveAddress));
    let prove_txkey_error = error.and_then(|e| e.field_message(ToolField::ProveTxKey));
    let prove_form_error = error.and_then(|e| e.form_message(ToolForm::Prove));
    let raw_tx_error = error.and_then(|e| e.field_message(ToolField::RawTx));
    let raw_form_error = error.and_then(|e| e.form_message(ToolForm::Raw));
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Private checks, server-side" }
                h1 { "Tools" }
            }
        }
        (key_notice())
        (explore::inspectors(values, error))
        section class="panel" {
            h2 class="panel-title" { "Decode outputs" }
            p class="muted small" { "Find outputs and decrypt their amounts. For a subaddress, use the account's root private view key." }
            form class="tool-form" method="post" action=(theme::link("/tools/decode-outputs")) autocomplete="off" {
                @if let Some(message) = decode_form_error {
                    p class="notice warn" role="alert" tabindex="-1" autofocus { (message) }
                }
                div class="form-row" {
                    label for="decode-tx" { "Transaction hash" }
                    input id="decode-tx" class="mono" type="text" name="tx_hash" value=(values.decode_tx) required spellcheck="false" autocomplete="off" placeholder="64 hex characters"
                        autofocus[decode_tx_error.is_some()]
                        aria-invalid=[decode_tx_error.map(|_| "true")]
                        aria-describedby=[decode_tx_error.map(|_| "decode-tx-error")];
                    @if let Some(message) = decode_tx_error {
                        p id="decode-tx-error" class="field-error" role="alert" { (message) }
                    }
                }
                div class="form-row" {
                    label for="decode-address" { "Address" }
                    input id="decode-address" class="mono" type="text" name="address" value=(values.decode_address) required spellcheck="false" autocomplete="off" placeholder="4… standard, 8… subaddress, or 4… integrated"
                        autofocus[decode_address_error.is_some()]
                        aria-invalid=[decode_address_error.map(|_| "true")]
                        aria-describedby=[decode_address_error.map(|_| "decode-address-error")];
                    @if let Some(message) = decode_address_error {
                        p id="decode-address-error" class="field-error" role="alert" { (message) }
                    }
                }
                div class="form-row" {
                    label for="decode-viewkey" { "Private view key" }
                    input id="decode-viewkey" class="mono" type="text" name="view_key" required spellcheck="false" autocomplete="off" autocapitalize="off" placeholder="64 hex characters"
                        autofocus[decode_viewkey_error.is_some()]
                        aria-invalid=[decode_viewkey_error.map(|_| "true")]
                        aria-describedby=[decode_viewkey_error.map(|_| "decode-viewkey-error")];
                    @if let Some(message) = decode_viewkey_error {
                        p id="decode-viewkey-error" class="field-error" role="alert" { (message) }
                    }
                }
                button type="submit" { "Decode outputs" }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Prove or check a payment" }
            p class="muted small" { "Given the recipient's address and the transaction's private key (get_tx_key in the wallet), verify that the transaction paid that address and see how much." }
            form class="tool-form" method="post" action=(theme::link("/tools/prove-payment")) autocomplete="off" {
                @if let Some(message) = prove_form_error {
                    p class="notice warn" role="alert" tabindex="-1" autofocus { (message) }
                }
                div class="form-row" {
                    label for="prove-tx" { "Transaction hash" }
                    input id="prove-tx" class="mono" type="text" name="tx_hash" value=(values.prove_tx) required spellcheck="false" autocomplete="off" placeholder="64 hex characters"
                        autofocus[prove_tx_error.is_some()]
                        aria-invalid=[prove_tx_error.map(|_| "true")]
                        aria-describedby=[prove_tx_error.map(|_| "prove-tx-error")];
                    @if let Some(message) = prove_tx_error {
                        p id="prove-tx-error" class="field-error" role="alert" { (message) }
                    }
                }
                div class="form-row" {
                    label for="prove-address" { "Recipient address" }
                    input id="prove-address" class="mono" type="text" name="address" value=(values.prove_address) required spellcheck="false" autocomplete="off" placeholder="4… or 8…"
                        autofocus[prove_address_error.is_some()]
                        aria-invalid=[prove_address_error.map(|_| "true")]
                        aria-describedby=[prove_address_error.map(|_| "prove-address-error")];
                    @if let Some(message) = prove_address_error {
                        p id="prove-address-error" class="field-error" role="alert" { (message) }
                    }
                }
                div class="form-row" {
                    label for="prove-txkey" { "Transaction private key" }
                    input id="prove-txkey" class="mono" type="text" name="tx_key" required spellcheck="false" autocomplete="off" autocapitalize="off" placeholder="64 hex characters"
                        autofocus[prove_txkey_error.is_some()]
                        aria-invalid=[prove_txkey_error.map(|_| "true")]
                        aria-describedby=[prove_txkey_error.map(|_| "prove-txkey-error")];
                    @if let Some(message) = prove_txkey_error {
                        p id="prove-txkey-error" class="field-error" role="alert" { (message) }
                    }
                }
                p class="hint" { "For mixed destinations, the main key can prove standard outputs. Append all additional transaction keys in order to check additional outputs." }
                button type="submit" { "Check payment" }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Inspect raw transaction hex" }
            p class="muted small" { "Decode a signed raw Monero transaction locally on the server. It is not checked against the chain; fields come from the serialized transaction itself." }
            form class="tool-form" method="post" action=(theme::link("/tools/raw-tx")) autocomplete="off" {
                @if let Some(message) = raw_form_error {
                    p class="notice warn" role="alert" tabindex="-1" autofocus { (message) }
                }
                div class="form-row" {
                    label for="raw-tx" { "Raw transaction hex" }
                    textarea id="raw-tx" class="mono" name="raw_tx" rows="6" spellcheck="false" autocomplete="off" placeholder="02000102…" required
                        autofocus[raw_tx_error.is_some()]
                        aria-invalid=[raw_tx_error.map(|_| "true")]
                        aria-describedby=[raw_tx_error.map(|_| "raw-tx-error")] { (values.raw_tx) }
                    @if let Some(message) = raw_tx_error {
                        p id="raw-tx-error" class="field-error" role="alert" { (message) }
                    }
                }
                button type="submit" { "Inspect transaction" }
            }
        }
    };
    layout("Tools", network, "tools", true, content)
}

pub fn decode_result_page(result: &DecodeResult, network: Option<Node>) -> HtmlPage {
    let incomplete = result.tx_pubkey.is_none()
        || result
            .outputs
            .iter()
            .any(|out| out.matched && !out.amount_verified);
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Decode outputs" }
                h1 { "Result" }
            }
            div class="actions" {
                a class="btn btn-ghost" href=(theme::link("/tools")) { "← Tools" }
                a class="btn btn-ghost" href=(theme::link(format!("/tx/{}", result.tx_hash))) { "Transaction" }
            }
        }
        div class="stat-grid" {
            (stat("Matched outputs", &result.matched_count.to_string(), Some(&format!("of {}", result.outputs.len()))))
            (stat(if incomplete { "Verified subtotal" } else { "Total received" }, &format!("{} XMR", result.total_xmr), Some(&format!("{} Piconero", commas_str(&result.total_atomic)))))
            (stat("Address type", &result.address_type, Some(&result.network)))
            (confirmation_stat(result.in_pool, result.confirmations))
        }
        @if result.tx_pubkey.is_none() {
            p class="notice warn" { "Missing transaction public key. Public amounts are visible, but ownership is unknown unless an additional key matches." }
        } @else if incomplete { p class="notice warn" { "The total is incomplete. Some matched amounts could not be verified." } }
        @if result.payment_id_matches == Some(false) { p class="notice warn" { "The integrated payment ID is missing or does not match. Amounts refer to the underlying address." } }
        section class="panel" {
            h2 class="panel-title" { "Details" }
            dl class="kv kv-wide" {
                dt { "Transaction" }
                dd class="mono break" { a href=(theme::link(format!("/tx/{}", result.tx_hash))) { (result.tx_hash) } }
                dt { "Address" }
                dd class="mono break" title="Click to select" { (result.address) }
                dt { "Transaction public key" }
                dd class="mono break" title="Click to select" { @if let Some(k) = &result.tx_pubkey { (k) } @else { "—" } }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Outputs" }
            div class="table-wrap" {
                table class="records" {
                    thead {
                        tr {
                            th class="num" { "#" }
                            th { "One-time public key" }
                            th { "Owned" }
                            th class="num" { "Amount" }
                        }
                    }
                    tbody {
                        @for out in &result.outputs {
                            tr class=(if out.matched { "row-match" } else { "" }) {
                                td data-label="Output" class="num muted" { (out.index) }
                                td data-label="One-time public key" class="mono break wide" title="Click to select" { (out.public_key) }
                                td data-label="Owned" {
                                    @if out.matched {
                                        span class="tag ok" { "yes" }
                                    } @else if result.tx_pubkey.is_none() {
                                        span class="muted" { "unknown" }
                                    } @else {
                                        span class="muted" { "no" }
                                    }
                                }
                                td data-label="Amount" class="num nowrap" {
                                    @if let Some(a) = &out.amount_xmr {
                                        (a) " XMR"
                                    } @else if out.matched {
                                        span class="tag warn" { "matched, amount unavailable" }
                                    } @else {
                                        span class="muted" { "—" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    HtmlPage::ok(layout("Decode outputs", network, "tools", true, content))
}

fn confirmation_stat(in_pool: bool, count: Option<u64>) -> Html {
    if in_pool {
        stat("Confirmations", "0", Some("in mempool"))
    } else if let Some(n) = count.filter(|&n| n > 0) {
        stat("Confirmations", &n.to_string(), Some("confirmed"))
    } else {
        stat("Confirmations", "Unknown", None)
    }
}

pub fn prove_result_page(result: &ProveResult, network: Option<Node>) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Prove payment" }
                h1 { @if result.found { "Payment verified" } @else if !result.outputs.is_empty() { "Payment ID not verified" } @else { "No matching outputs" } }
            }
            div class="actions" {
                a class="btn btn-ghost" href=(theme::link("/tools")) { "← Tools" }
                a class="btn btn-ghost" href=(theme::link(format!("/tx/{}", result.tx_hash))) { "Transaction" }
            }
        }
        @if result.found {
            p class="receipt" { "Payment verification receipt · " (crate::format::format_utc(crate::format::now_unix())) " · Print or save as PDF using your browser. This receipt records the check and contains no private keys." }
            p class="notice ok" { "This transaction contains " strong { (result.total_xmr) " XMR" } " for the supplied address." @if result.payment_id_matches == Some(true) { " The integrated payment ID matches." } }
        } @else if !result.outputs.is_empty() {
            p class="notice warn" { "The outputs match the underlying address, but the integrated payment ID is missing or does not match." }
        } @else {
            p class="notice warn" { "No outputs in this transaction were proven to belong to the supplied address with this transaction key." }
        }
        div class="stat-grid" {
            (stat("Total", &format!("{} XMR", result.total_xmr), Some(&format!("{} Piconero", commas_str(&result.total_atomic)))))
            (stat("Matched outputs", &result.outputs.len().to_string(), None))
            (confirmation_stat(result.in_pool, result.confirmations))
            (stat("Address type", &result.address_type, Some(&result.network)))
        }
        section class="panel" {
            h2 class="panel-title" { "Details" }
            dl class="kv kv-wide" {
                dt { "Transaction" }
                dd class="mono break" { a href=(theme::link(format!("/tx/{}", result.tx_hash))) { (result.tx_hash) } }
                dt { "Recipient" }
                dd class="mono break" title="Click to select" { (result.address) }
                dt { "Block height" }
                dd {
                    @if let Some(h) = result.block_height {
                        a class="mono" href=(theme::link(format!("/block/{h}"))) { "#" (h) }
                    } @else if result.in_pool {
                        "mempool"
                    } @else {
                        "Unknown"
                    }
                }
                @if result.double_spend_seen {
                    dt { "Warning" }
                    dd { span class="tag warn" { "double spend seen" } }
                }
            }
        }
        @if !result.outputs.is_empty() {
            section class="panel" {
                h2 class="panel-title" { "Matched outputs" }
                div class="table-wrap" {
                    table class="records" {
                        thead {
                            tr {
                                th class="num" { "#" }
                                th { "One-time public key" }
                                th class="num" { "Amount" }
                            }
                        }
                        tbody {
                            @for out in &result.outputs {
                                tr {
                                    td data-label="Output" class="num muted" { (out.index) }
                                    td data-label="One-time public key" class="mono break wide" title="Click to select" { (out.public_key) }
                                    td data-label="Amount" class="num nowrap" { (out.amount_xmr) " XMR" }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    HtmlPage::ok(layout("Payment proof", network, "tools", true, content))
}

pub fn raw_tx_result_page(tx: &TxDetail, network: Option<Node>) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Local decode · not checked against the chain" }
                h1 class="hash-title mono break" title="Click to select" { (tx.hash) }
            }
            div class="actions" {
                a class="btn btn-ghost" href=(theme::link("/tools")) { "← Tools" }
            }
        }
        (tx_detail_body(tx, false, false))
    };
    HtmlPage::ok(layout("Raw transaction", network, "tools", true, content))
}
