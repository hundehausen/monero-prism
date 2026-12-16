use super::transaction::tx_detail_body;
use super::*;

pub fn tools_page(network: Option<Node>, prefill_tx: Option<&str>) -> HtmlPage {
    let txval = prefill_tx.unwrap_or("");
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Private checks, server-side" }
                h1 { "Tools" }
            }
        }
        (key_notice())
        (explore::inspectors())
        section class="panel" {
            h2 class="panel-title" { "Decode outputs" }
            p class="muted small" { "Find outputs and decrypt their amounts. For a subaddress, use the account's root private view key." }
            form class="tool-form" method="post" action=(theme::link("/tools/decode-outputs")) autocomplete="off" {
                div class="form-row" {
                    label for="decode-tx" { "Transaction hash" }
                    input id="decode-tx" class="mono" type="text" name="tx_hash" value=(txval) required spellcheck="false" autocomplete="off" placeholder="64 hex characters";
                }
                div class="form-row" {
                    label for="decode-address" { "Address" }
                    input id="decode-address" class="mono" type="text" name="address" required spellcheck="false" autocomplete="off" placeholder="4… standard, 8… subaddress, or 4… integrated";
                }
                div class="form-row" {
                    label for="decode-viewkey" { "Private view key" }
                    input id="decode-viewkey" class="mono" type="text" name="view_key" required spellcheck="false" autocomplete="off" autocapitalize="off" placeholder="64 hex characters";
                }
                button type="submit" { "Decode outputs" }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Prove or check a payment" }
            p class="muted small" { "Given the recipient's address and the transaction's private key (get_tx_key in the wallet), verify that the transaction paid that address and see how much." }
            form class="tool-form" method="post" action=(theme::link("/tools/prove-payment")) autocomplete="off" {
                div class="form-row" {
                    label for="prove-tx" { "Transaction hash" }
                    input id="prove-tx" class="mono" type="text" name="tx_hash" value=(txval) required spellcheck="false" autocomplete="off" placeholder="64 hex characters";
                }
                div class="form-row" {
                    label for="prove-address" { "Recipient address" }
                    input id="prove-address" class="mono" type="text" name="address" required spellcheck="false" autocomplete="off" placeholder="4… or 8…";
                }
                div class="form-row" {
                    label for="prove-txkey" { "Transaction private key" }
                    input id="prove-txkey" class="mono" type="text" name="tx_key" required spellcheck="false" autocomplete="off" autocapitalize="off" placeholder="64 hex characters";
                }
                p class="hint" { "For mixed destinations, the main key can prove standard outputs. Append all additional transaction keys in order to check additional outputs." }
                button type="submit" { "Check payment" }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Inspect raw transaction hex" }
            p class="muted small" { "Decode a signed raw Monero transaction locally on the server. It is not checked against the chain; fields come from the serialized transaction itself." }
            form class="tool-form" method="post" action=(theme::link("/tools/raw-tx")) autocomplete="off" {
                div class="form-row" {
                    label for="raw-tx" { "Raw transaction hex" }
                    textarea id="raw-tx" class="mono" name="raw_tx" rows="6" spellcheck="false" autocomplete="off" placeholder="02000102…" required { }
                }
                button type="submit" { "Inspect transaction" }
            }
        }
    };
    HtmlPage::ok(layout("Tools", network, "tools", true, content))
}

pub fn decode_result_page(result: &DecodeResult, network: Option<Node>) -> HtmlPage {
    let incomplete = result.tx_pubkey.is_none()
        || result
            .outputs
            .iter()
            .any(|out| out.matched && !out.amount_verified);
    let conf_sub = result
        .confirmations
        .map(|c| format!("{c} confirmations"))
        .unwrap_or_default();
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
            (stat("Status", if result.in_pool { "mempool" } else { "confirmed" }, if conf_sub.is_empty() { None } else { Some(conf_sub.as_str()) }))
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
                dd class="mono break" { (result.address) }
                dt { "Transaction public key" }
                dd class="mono break" { @if let Some(k) = &result.tx_pubkey { (k) } @else { "—" } }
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
                                td data-label="One-time public key" class="mono break wide" { (out.public_key) }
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
            (stat("Confirmations", &result.confirmations.map(|c| c.to_string()).unwrap_or_else(|| "0".into()), Some(if result.in_pool { "in mempool" } else { "confirmed" })))
            (stat("Address type", &result.address_type, Some(&result.network)))
        }
        section class="panel" {
            h2 class="panel-title" { "Details" }
            dl class="kv kv-wide" {
                dt { "Transaction" }
                dd class="mono break" { a href=(theme::link(format!("/tx/{}", result.tx_hash))) { (result.tx_hash) } }
                dt { "Recipient" }
                dd class="mono break" { (result.address) }
                dt { "Block height" }
                dd {
                    @if let Some(h) = result.block_height {
                        a class="mono" href=(theme::link(format!("/block/{h}"))) { "#" (h) }
                    } @else {
                        "mempool"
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
                                    td data-label="One-time public key" class="mono break wide" { (out.public_key) }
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
                h1 class="hash-title mono break" { (tx.hash) }
            }
            div class="actions" {
                a class="btn btn-ghost" href=(theme::link("/tools")) { "← Tools" }
            }
        }
        (tx_detail_body(tx, false, false))
    };
    HtmlPage::ok(layout("Raw transaction", network, "tools", true, content))
}
