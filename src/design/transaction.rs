use super::*;

pub(super) fn tx_detail_body(tx: &TxDetail, tools_enabled: bool, on_chain_page: bool) -> Html {
    let rate = tx
        .fee_atomic
        .as_deref()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|_| !tx.coinbase && !tx.pruned_partial && tx.size > 0)
        .map(|fee| crate::format::format_xmr(fee as u128 * 1000 / tx.size as u128));
    let coinbase_reward = if tx.coinbase && !tx.outputs.is_empty() {
        tx.outputs.iter().try_fold(0u128, |sum, out| {
            let amount = out.amount_atomic.as_deref()?.parse::<u128>().ok()?;
            sum.checked_add(amount)
        })
    } else {
        None
    };
    html! {
        @if tx.pruned_partial {
            p class="notice warn" { "This node returned incomplete transaction data (it may be pruned). Some fields are unavailable." }
        }
        @if tx.double_spend_seen {
            p class="notice warn" { "The daemon reports a potential double spend for this transaction." }
        }
        @if tx.coinbase {
            p class="notice" { "Coinbase (miner reward) transaction." }
        }
        @let mined = tx.block_height.filter(|_| !tx.in_pool);
        @let block_stat = match mined {
            Some(h) => format!("#{h}"),
            None if tx.in_pool => "mempool".into(),
            None => "—".into(),
        };
        div class="stat-grid" {
            @if on_chain_page {
                @if let Some(h) = mined {
                    a href=(theme::link(format!("/block/{h}"))) { (stat("Block", &block_stat, tx.timestamp_utc.as_deref())) }
                } @else { (stat("Block", &block_stat, None)) }
            }
            @if tx.coinbase {
                @if let Some(reward) = coinbase_reward {
                    (stat("Miner reward (XMR)", &crate::format::format_xmr(reward), Some(&format!("{} Piconero", commas(reward)))))
                } @else {
                    (stat("Miner reward (XMR)", "—", None))
                }
            } @else {
                @let fee = stat("Fee (XMR)", tx.fee_xmr.as_deref().unwrap_or("—"), tx.fee_atomic.as_ref().map(|v| format!("{} Piconero",commas_str(v))).as_deref());
                @if let Some(weight) = tx.weight.filter(|w| (1..=crate::fees::MAX_WEIGHT).contains(w)) {
                    a href=(theme::link(format!("/fees?weight={weight}"))) title="Compare current fees for this weight" { (fee) }
                } @else { (fee) }
                @if let Some(rate) = &rate { (stat("Fee rate", rate, Some("XMR / kB"))) }
            }
            (stat(if tx.pruned_partial { "Available data" } else { "Size" }, &format!("{} B", tx.size), tx.weight.map(|w| format!("Weight {w}")).as_deref()))
        }
        @if tx.outputs.iter().any(|out| out.amount_xmr.is_none()) {
            p class="notice" { "RingCT hides payment amounts. The fee is public, but only someone with the appropriate keys can verify a payment." }
        }
        details class="panel" {
            summary { "Technical details" }
            dl class="kv kv-wide" {
                dt { "Version" } dd { (tx.version) }
                dt { "Unlock time" } dd { (tx.unlock_time) }
                @if let Some(t) = &tx.rct_type {
                    dt { "RingCT" } dd { (t) @if let Some(code) = tx.rct_type_code { " (" (code) ")" } }
                }
                dt { "Transaction public key" }
                dd class="mono break" title="Click to select" { @if let Some(k) = &tx.tx_pubkey { (k) } @else { "—" } }
                @if !tx.additional_pubkeys.is_empty() {
                    dt { "Additional public keys" }
                    dd class="mono break" title="Click to select" {
                        @for (i, k) in tx.additional_pubkeys.iter().enumerate() {
                            @if i > 0 { br; }
                            (k)
                        }
                    }
                }
                @if let Some(pid) = &tx.payment_id {
                    dt { "Payment ID" }
                    dd class="mono break" title="Click to select" { (pid) }
                }
                @if let Some(pid) = &tx.encrypted_payment_id {
                    dt { "Encrypted payment ID" }
                    dd class="mono break" title="Click to select" { (pid) " (ciphertext)" }
                }
                @if tx.extra_fields.is_empty() {
                    dt { "Extra field" }
                    dd class="mono break" title="Click to select" { @if tx.extra_hex.is_empty() { "—" } @else { (tx.extra_hex) } }
                } @else {
                    dt { "Extra fields" }
                    dd {
                        div class="table-wrap" {
                            table class="compact" {
                                tbody {
                                    @for f in &tx.extra_fields {
                                        tr {
                                            td class="muted nowrap" { (f.kind) }
                                            td class="mono break" title="Click to select" { (f.value) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        @if on_chain_page && tx.raw_available {
            details class="panel" {
                summary { "Raw transaction hex" }
                a href=(format!("/tx/{}/raw", tx.hash)) { "Open as plain text" }
                @if let Some(raw) = &tx.raw_hex { pre class="mono break" title="Click to select" { (raw) } }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Inputs (" (tx.inputs.len()) ")" }
            @let shared = rings::shared_members(&tx.inputs);
            @if tx.inputs.iter().any(|i| !i.ring_members.is_empty()) {
                p class="small muted" {
                    "Each ring includes the spent output among possible decoys. The signature does not reveal which member was spent."
                    @if !shared.is_empty() {
                        " Outputs appearing in multiple rings: " (shared.len()) "."
                    }
                }
            }
            @if tx.inputs.is_empty() {
                p class="empty" { "No input data available." }
            }
            @for (idx, input) in tx.inputs.iter().enumerate() {
                div class="input-block" {
                    h3 class="subhead" { "Input #" (idx) }
                    @if input.coinbase {
                        p class="muted" {
                            "Coinbase input · block height "
                            @if let Some(h) = input.height { span class="mono" { (h) } } @else { "—" }
                        }
                    } @else {
                        dl class="kv" {
                            dt { "Key image" }
                            dd class="mono break" title="Click to select" { @if let Some(ki) = &input.key_image { (ki) } @else { "—" } }
                            dt { "Ring size" }
                            dd { (input.ring_indices.len()) }
                            dt { "Amount" }
                            dd class="muted" {
                                @if input.amount_atomic == "0" && tx.version > 1 { "encrypted (RingCT)" }
                                @else { (input.amount_atomic) " Piconero" }
                            }
                        }
                        @if input.key_offsets.is_empty() {
                            p class="empty" { "No ring members." }
                        } @else if !tx.ring_lookup_available {
                            p class="notice" {
                                @if let Some(note) = &tx.ring_lookup_note {
                                    (note) " "
                                } @else {
                                    "Ring member details are unavailable on this node. "
                                }
                                "Global indices: "
                                span class="mono break" title="Click to select" { (join_u64(&input.ring_indices)) }
                            }
                        } @else {
                            details {
                                summary { "Ring members (" (input.ring_members.len()) ")" }
                                (rings::visualization(&input.ring_members, mined))
                                div class="table-wrap" {
                                table class="compact records ring-table" {
                                    thead {
                                        tr {
                                            th { "#" }
                                            th class="num" { "Global index" }
                                            th { "Block" }
                                            th class="num" { "Blocks old now" }
                                            th class="num" title="Estimated at 2 minutes per block" { "Age now" }
                                            @if mined.is_some() { th class="num" { "At inclusion" } }
                                            th { "Transaction" }
                                            th { "Public key" }
                                            th class="num" { "Unlocked" }
                                        }
                                    }
                                    tbody {
                                        @for (mi, m) in input.ring_members.iter().enumerate() {
                                            tr {
                                                td data-label="Member" class="muted" { (mi) }
                                                td data-label="Index" class="num mono" {
                                                    (m.index)
                                                    @if shared.contains(&(input.amount_atomic.as_str(), m.index)) {
                                                        " " span class="tag" { "Shared" }
                                                    }
                                                }
                                                td data-label="Block" class="mono nowrap" {
                                                    @if let Some(h) = m.height { a href=(theme::link(format!("/block/{h}"))) { (h) } } @else { "—" }
                                                }
                                                td data-label="Blocks old now" class="num nowrap muted" {
                                                    @if let Some(a) = m.age_blocks { (commas(a as u128)) } @else { "—" }
                                                }
                                                td data-label="Age now" class="num nowrap muted" {
                                                    @if let Some(t) = &m.age_time { (t) } @else { "—" }
                                                }
                                                @if let Some(h) = mined {
                                                    td data-label="At inclusion" class="num nowrap" {
                                                        @if let Some(age) = rings::age(m, Some(h)) {
                                                            (crate::format::format_duration(age))
                                                        } @else { "—" }
                                                    }
                                                }
                                                td data-label="Transaction" class="mono wide" title=[m.txid.as_deref()] {
                                                    @if let Some(t) = &m.txid { a href=(theme::link(format!("/tx/{t}"))) { (short_hash(t)) } } @else { "—" }
                                                }
                                                td data-label="Key" class="mono break wide" title=(match &m.key { Some(k) => format!("{k} · Click to select"), None => "Click to select".to_string() }) {
                                                    @if let Some(k) = &m.key { (k) } @else { "—" }
                                                }
                                                td data-label="Unlocked" class="num" {
                                                    @if let Some(u) = m.unlocked {
                                                        @if u { "yes" } @else { "no" }
                                                    } @else { "—" }
                                                }
                                            }
                                        }
                                    }
                                }
                                }
                            }
                        }
                    }
                }
            }
        }

        section class="panel" {
            h2 class="panel-title" { "Outputs (" (tx.outputs.len()) ")" }
            @if tx.outputs.is_empty() {
                p class="empty" { "No output data available." }
            } @else {
                div class="table-wrap" {
                    table class="records" {
                        thead {
                            tr {
                                th class="num" { "#" }
                                th { "One-time public key" }
                                th { "View tag" }
                                th class="num" { "Amount" }
                            }
                        }
                        tbody {
                            @for out in &tx.outputs {
                                tr {
                                    td data-label="Output" class="num muted" { (out.index) }
                                    td data-label="One-time public key" class="mono break wide" title="Click to select" { (out.public_key) }
                                    td data-label="View tag" class="mono" { @if let Some(vt) = out.view_tag { (format!("{vt:02x}")) } @else { "—" } }
                                    td data-label="Amount" class="num nowrap" {
                                        @if let Some(a) = &out.amount_xmr { (a) " XMR" } @else { span class="muted" { "encrypted" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        (explore::glossary())
        @if on_chain_page && tools_enabled && !tx.hash.is_empty() {
            section class="panel tools-on-tx" id="verify" {
                h2 class="panel-title" { "Verify this transaction" }
                (key_notice())
                details class="tool-details" {
                    summary { "Decode outputs (address + private view key)" }
                    form class="tool-form" method="post" action=(theme::link("/tools/decode-outputs")) autocomplete="off" {
                        input type="hidden" name="tx_hash" value=(tx.hash);
                        div class="form-row" {
                            label for="tx-decode-address" { "Address" }
                            input id="tx-decode-address" class="mono" type="text" name="address" required spellcheck="false" autocomplete="off" placeholder="4… or 8…";
                        }
                        div class="form-row" {
                            label for="tx-decode-viewkey" { "Private view key" }
                            input id="tx-decode-viewkey" class="mono" type="text" name="view_key" required spellcheck="false" autocomplete="off" autocapitalize="off" placeholder="64 hex characters";
                        }
                        button type="submit" { "Decode outputs" }
                    }
                }
                details class="tool-details" {
                    summary { "Prove payment (recipient address + tx key)" }
                    form class="tool-form" method="post" action=(theme::link("/tools/prove-payment")) autocomplete="off" {
                        input type="hidden" name="tx_hash" value=(tx.hash);
                        div class="form-row" {
                            label for="tx-prove-address" { "Recipient address" }
                            input id="tx-prove-address" class="mono" type="text" name="address" required spellcheck="false" autocomplete="off" placeholder="4… or 8…";
                        }
                        div class="form-row" {
                            label for="tx-prove-txkey" { "Transaction private key" }
                            input id="tx-prove-txkey" class="mono" type="text" name="tx_key" required spellcheck="false" autocomplete="off" autocapitalize="off" placeholder="64 hex characters";
                        }
                        p class="hint" { "For additional outputs, append the additional transaction keys in order." }
                        button type="submit" { "Check payment" }
                    }
                }
                p class="small muted" { a href=(theme::link(format!("/tools?tx={}", tx.hash))) { "Open in Tools" } }
            }
        }
    }
}

fn join_u64(values: &[u64]) -> String {
    values
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn tx_page(
    tx: &TxDetail,
    network: Option<Node>,
    tools_enabled: bool,
    live: bool,
    block: Option<&crate::rpc::GetBlockResult>,
    private: bool,
) -> HtmlPage {
    let (status, pending) = tracking::status(tx, crate::format::now_unix());
    let interval = (live && pending).then_some(30);
    let path = format!("/tx/{}", tx.hash);
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" {
                    "Transaction "
                    @if tx.double_spend_seen { span class="badge badge-warn" { "double spend seen" } }
                }
                h1 class="hash-title mono break" title="Click to select" { (tx.hash) }
            }
            div class="actions" {
                @if private {
                    form method="post" action=(theme::link("/search")) {
                        input type="hidden" name="q" value=(tx.hash);
                        button class="btn btn-ghost" type="submit" { "↻ Refresh" }
                    }
                    a class="btn btn-ghost" href=(theme::link(&path)) title="Open the TXID in the address bar" { "Permalink" }
                    @if pending {
                        a class="btn btn-ghost" href=(theme::link(format!("{path}?live=1"))) title="Track confirmations with the TXID in the address bar" { "Auto-refresh" }
                    }
                } @else {
                    (refresh_controls(interval, if !pending { "" } else if live { &path } else { "?live=1" }))
                    a class="btn btn-ghost" href=(theme::link(format!("/share/tx/{}", tx.hash))) { "QR code" }
                }
                @if tools_enabled {
                    a class="btn" href=(if live && pending { theme::link(format!("{path}#verify")) } else { "#verify".into() }) { "Verify payment" }
                }
            }
        }
        @if let Some(block) = block {
            (explore::neighbors(block, &tx.hash))
        }
        (status)
        (tx_detail_body(tx, tools_enabled && interval.is_none(), true))
    };
    HtmlPage::ok(layout_with_search(
        &if private {
            "Search result".into()
        } else {
            format!("Tx {}", short_hash(&tx.hash))
        },
        network,
        if tx.in_pool { "mempool" } else { "home" },
        tools_enabled,
        content,
        private.then_some(&tx.hash),
    ))
    .with_refresh(interval)
}

#[test]
fn raw_transaction_result_shows_ring_lookup_note() {
    let parsed =
        crate::crypto::parse_tx_hex(include_str!("../../tests/fixtures/pruned.hex")).unwrap();
    let detail = crate::crypto::build_tx_detail(&parsed, None, None, 0);
    let page = crate::design::raw_tx_result_page(&detail, None);
    assert!(page.body.contains("Ring member lookup was not performed."));
    assert!(!page.body.contains("unavailable on this node"));
    assert!(
        page.body
            .contains("class=\"hash-title mono break\" title=\"Click to select\"")
    );
}

#[test]
fn coinbase_transaction_shows_reward_instead_of_fee() {
    let parsed =
        crate::crypto::parse_tx_hex(include_str!("../../tests/fixtures/pruned.hex")).unwrap();
    let mut detail = crate::crypto::build_tx_detail(&parsed, None, None, 0);
    detail.coinbase = true;
    detail.fee_atomic = Some("0".into());
    detail.fee_xmr = Some("0".into());
    detail.outputs = vec![
        crate::views::TxOutputView {
            index: 0,
            amount_atomic: Some("500000000000".into()),
            amount_xmr: Some("0.5".into()),
            amount_known: true,
            public_key: "00".into(),
            view_tag: None,
        },
        crate::views::TxOutputView {
            index: 1,
            amount_atomic: Some("100000000000".into()),
            amount_xmr: Some("0.1".into()),
            amount_known: true,
            public_key: "11".into(),
            view_tag: None,
        },
    ];
    let html = tx_detail_body(&detail, false, true).into_string();
    assert!(html.contains("Miner reward (XMR)"));
    assert!(html.contains("0.6"));
    assert!(html.contains("600,000,000,000 Piconero"));
    assert!(!html.contains("Fee (XMR)"));
    assert!(!html.contains("Fee rate"));
    assert!(!html.contains("/fees?weight="));
}
