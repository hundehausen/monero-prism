use crate::config::VERSION;
use crate::format::{commas, short_hash};
use crate::views::*;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use maud::{DOCTYPE, Html, html};

pub struct HtmlPage {
    pub status: StatusCode,
    pub body: String,
    pub cache: &'static str,
}

impl HtmlPage {
    pub fn ok(markup: Html) -> HtmlPage {
        HtmlPage {
            status: StatusCode::OK,
            body: markup.into_string(),
            cache: "no-store",
        }
    }
    pub fn status(status: StatusCode, markup: Html) -> HtmlPage {
        HtmlPage {
            status,
            body: markup.into_string(),
            cache: "no-store",
        }
    }
}

impl IntoResponse for HtmlPage {
    fn into_response(self) -> Response {
        let mut resp = (
            self.status,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            self.body,
        )
            .into_response();
        if let Ok(v) = HeaderValue::from_str(self.cache) {
            resp.headers_mut().insert(header::CACHE_CONTROL, v);
        }
        resp
    }
}

fn nav_class(active: bool) -> &'static str {
    if active {
        "nav-link active"
    } else {
        "nav-link"
    }
}

pub fn layout(
    title: &str,
    network: Option<&str>,
    active: &str,
    tools_enabled: bool,
    content: Html,
) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                meta name="referrer" content="no-referrer";
                meta name="description" content="A minimal, zero-JavaScript, privacy-first Monero block explorer.";
                title { (title) " · monero-prism" }
                link rel="icon" href="/assets/icon.svg" type="image/svg+xml";
                link rel="stylesheet" href="/static/style.css";
            }
            body {
                a class="skip" href="#main" { "Skip to content" }
                header class="site-header" {
                    div class="header-inner" {
                        div class="brand-row" {
                            a class="brand" href="/" {
                                img class="brand-mark" src="/assets/icon.svg" alt="" width="24" height="24";
                                span class="brand-name" { "monero-prism" }
                            }
                            @if let Some(net) = network {
                                span class="badge" { (net) }
                            }
                        }
                        nav class="nav" aria-label="Primary" {
                            a class=(nav_class(active == "home")) href="/" { "Blocks" }
                            a class=(nav_class(active == "mempool")) href="/mempool" { "Mempool" }
                            a class=(nav_class(active == "altblocks")) href="/altblocks" { "Altblocks" }
                            @if tools_enabled {
                                a class=(nav_class(active == "tools")) href="/tools" { "Tools" }
                            }
                            a class=(nav_class(active == "api")) href="/api" { "API" }
                        }
                    }
                    div class="search-row" {
                        form class="search" method="get" action="/search" role="search" {
                            input type="search" name="q" placeholder="Block height, block hash, or tx hash" autocomplete="off" spellcheck="false" aria-label="Search the chain";
                            button type="submit" { "Search" }
                        }
                    }
                }
                main id="main" class="container" {
                    (content)
                }
                footer class="site-footer" {
                    div class="footer-inner" {
                        span { "monero-prism v" (VERSION) " · no JavaScript · no cookies · no external requests" }
                        span class="footer-links" {
                            a href="/api" { "API" }
                            " · "
                            a href="/health" { "Health" }
                            " · "
                            a href="https://github.com/hundehausen/monero-prism" { "Source" }
                        }
                    }
                }
            }
        }
    }
}

fn stat(label: &str, value: &str, sub: Option<&str>) -> Html {
    html! {
        div class="stat" {
            span class="stat-label" { (label) }
            span class="stat-value" { (value) }
            @if let Some(s) = sub {
                span class="stat-sub" { (s) }
            }
        }
    }
}

fn panel(title: &str, body: Html) -> Html {
    html! {
        section class="panel" {
            h2 class="panel-title" { (title) }
            (body)
        }
    }
}

fn pager(prev: Option<String>, next: Option<String>, label: &str) -> Html {
    html! {
        div class="pager" {
            @if let Some(href) = prev {
                a class="btn btn-ghost" href=(href) { "← Newer" }
            } @else {
                span class="btn btn-ghost disabled" { "← Newer" }
            }
            span class="pager-label muted" { (label) }
            @if let Some(href) = next {
                a class="btn btn-ghost" href=(href) { "Older →" }
            } @else {
                span class="btn btn-ghost disabled" { "Older →" }
            }
        }
    }
}

fn blocks_table(blocks: &[HeaderView]) -> Html {
    html! {
        div class="table-wrap" {
            table {
                thead {
                    tr {
                        th { "Height" }
                        th { "Hash" }
                        th class="num" { "Txs" }
                        th class="num" { "Weight" }
                        th class="num" { "Reward" }
                        th { "Age" }
                    }
                }
                tbody {
                    @for b in blocks {
                        tr {
                            td class="mono nowrap" {
                                a href=(format!("/block/{}", b.height)) { (commas(b.height as u128)) }
                            }
                            td class="mono" title=(b.hash) {
                                a href=(format!("/block/{}", b.hash)) { (short_hash(&b.hash)) }
                            }
                            td class="num" { (b.num_txes) }
                            td class="num nowrap" { (commas(b.block_weight as u128)) }
                            td class="num nowrap" { (b.reward_xmr) " XMR" }
                            td class="nowrap muted" title=(b.timestamp_utc) { (b.age_display) }
                        }
                    }
                }
            }
        }
    }
}

pub fn home_page(
    net: &NetworkView,
    blocks: &[HeaderView],
    page: u64,
    prev_page: Option<u64>,
    next_page: Option<u64>,
    tools_enabled: bool,
) -> HtmlPage {
    let prev_href = if page == 0 {
        None
    } else {
        Some(match prev_page {
            Some(0) | None => "/".to_string(),
            Some(p) => format!("/page/{p}"),
        })
    };
    let next_href = next_page.map(|p| format!("/page/{p}"));
    let page_label = if page == 0 {
        "Latest blocks".to_string()
    } else {
        format!("Page {}", page + 1)
    };

    let content = html! {
        section class="hero" {
            div class="hero-head" {
                p class="eyebrow" { "Monero " (net.network) }
                h1 { "The chain, in plain text." }
                p class="lede" {
                    "Block " a class="mono" href=(format!("/block/{}", net.height)) { (commas(net.height as u128)) }
                    " · " (net.tip_age_display) " · " (if net.synchronized { "node synchronized" } else { "node syncing" })
                }
            }
            div class="stat-grid" {
                (stat("Height", &commas(net.height as u128), Some(&net.top_hash)))
                (stat("Difficulty", &commas_str(&net.difficulty), None))
                (stat("Hashrate", &net.hashrate_display, None))
                (stat("Block reward", &format!("{} XMR", net.block_reward_xmr), Some(&format!("last block weight {}", commas(net.block_weight as u128)))))
                @let pool = net.mempool_bytes.zip(net.mempool_fee_xmr.as_ref()).map(|(bytes,fee)| format!("{} · {fee} XMR fees",crate::format::format_bytes(bytes)));
                (stat("Mempool", &format!("{} txs", net.mempool_txs), Some(pool.as_deref().unwrap_or("Pool statistics unavailable"))))
                (stat("Base fee", &net.fee_base_xmr_per_kb.as_ref().map(|v| format!("{v} XMR/kB")).unwrap_or_else(|| "Unavailable".into()), net.fee_base_per_byte.as_ref().map(|v| format!("{v} pico/byte")).as_deref()))
            }
        }

        div class="grid-2" {
            section class="panel" {
                div class="panel-head" {
                    h2 class="panel-title" { (page_label) }
                    span class="muted small" { "newest first" }
                }
                @if blocks.is_empty() {
                    p class="empty" { "No blocks on this page." }
                } @else {
                    (blocks_table(blocks))
                }
                (pager(prev_href, next_href, &format!("tip {}", commas(net.height as u128))))
            }

            div class="stack" {
                (panel("Node", html! {
                    dl class="kv" {
                        dt { "RPC mode" }
                        dd {
                            @if net.restricted {
                                "Restricted"
                                @if net.unrestricted_available { " + unrestricted" }
                            } @else {
                                "Unrestricted"
                            }
                        }
                        dt { "Status" }
                        dd {
                            @if net.offline {
                                span class="tag warn" { "offline" }
                            } @else if net.synchronized {
                                span class="tag ok" { "synchronized" }
                            } @else {
                                span class="tag warn" { "syncing" }
                            }
                        }
                        dt { "Peers" }
                        dd {
                            @if net.peer_count > 0 {
                                (net.peer_count) " (" (net.incoming_connections) " in / " (net.outgoing_connections) " out)"
                            } @else if net.unrestricted_available {
                                "0"
                            } @else {
                                "hidden by restricted RPC"
                            }
                        }
                        dt { "Node version" }
                        dd { @if let Some(v) = &net.node_version { (v) } @else { "hidden by restricted RPC" } }
                        dt { "Database" }
                        dd { (net.database_size_display) }
                        dt { "Total txs" }
                        dd { (commas(net.tx_count as u128)) }
                        dt { "Network" }
                        dd { (net.network) " · target " (net.target_block_time) "s" }
                    }
                }))

                (panel("Mempool", html! {
                    dl class="kv" {
                        dt { "Transactions" }
                        dd { a href="/mempool" { (net.mempool_txs) } }
                        dt { "Size" }
                        dd { (net.mempool_bytes.map(crate::format::format_bytes).unwrap_or_else(|| "—".into())) }
                        dt { "Total fees" }
                        dd { @if let Some(fee) = &net.mempool_fee_xmr { (fee) " XMR" } @else { "—" } }
                        dt { "Oldest" }
                        dd { @if let Some(age) = &net.mempool_oldest_age { (age) } @else { "—" } }
                    }
                }))

                @if !net.fee_tiers.is_empty() {
                    (panel("Fee estimate", html! {
                        table class="compact" {
                            thead { tr { th { "Tier" } th class="num" { "XMR / kB" } } }
                            tbody {
                                @for (i, tier) in net.fee_tiers.iter().enumerate() {
                                    tr {
                                        td { (match i { 0 => "Low", 1 => "Medium", 2 => "High", 3 => "Fastest", _ => "Tier" }) }
                                        td class="num mono" { (tier.xmr_per_kb) }
                                    }
                                }
                            }
                        }
                    }))
                }
            }
        }
    };
    HtmlPage::ok(layout(
        "Blocks",
        Some(&net.network),
        "home",
        tools_enabled,
        content,
    ))
}

fn commas_str(decimal: &str) -> String {
    if let Ok(n) = decimal.parse::<u128>() {
        commas(n)
    } else {
        decimal.to_string()
    }
}

pub fn block_page(block: &BlockView, network: Option<&str>, tools_enabled: bool) -> HtmlPage {
    let h = &block.header;
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Block" }
                h1 { "#" (commas(h.height as u128)) }
                p class="hash-line mono" { (h.hash) }
            }
            div class="actions" {
                @if let Some(prev) = block.prev_height {
                    a class="btn btn-ghost" href=(format!("/block/{prev}")) { "← Prev" }
                }
                @if let Some(next) = block.next_height {
                    a class="btn btn-ghost" href=(format!("/block/{next}")) { "Next →" }
                }
                @if block.raw_available {
                    a class="btn btn-ghost" href=(format!("/block/{}/raw", h.hash)) { "Raw hex" }
                }
            }
        }

        div class="stat-grid" {
            (stat("Timestamp", &h.timestamp_utc, Some(&h.age_display)))
            (stat("Transactions", &block.tx_count.to_string(), Some(&format!("miner + {}", block.txs.len()))))
            (stat("Block weight", &commas(h.block_weight as u128), block.raw_available.then(|| format!("block blob {}", crate::format::format_bytes(block.raw_size_bytes))).as_deref()))
            (stat("Reward", &format!("{} XMR", h.reward_xmr), None))
            (stat("Difficulty", &commas_str(&h.difficulty), None))
            (stat("Version", &format!("{}.{}", h.major_version, h.minor_version), Some(&format!("nonce {}", h.nonce))))
        }

        @if let Some(note) = &block.unavailable_note {
            p class="notice warn" { (note) }
        }

        section class="panel" {
            h2 class="panel-title" { "Transactions" }
            @if let Some(miner) = &block.miner_tx_hash {
                p class="muted small" { "Miner transaction: " a class="mono" href=(format!("/tx/{miner}")) { (short_hash(miner)) } }
            }
            @if block.txs.is_empty() {
                p class="empty" { "This block contains no non-coinbase transactions." }
            } @else {
                div class="table-wrap" {
                    table {
                        thead {
                            tr {
                                th { "Transaction" }
                                th { "Type" }
                                th class="num" { "Ring" }
                                th class="num" { "In / Out" }
                                th class="num" { "Fee" }
                                th class="num" { "Size" }
                            }
                        }
                        tbody {
                            @for tx in &block.txs {
                                tr {
                                    td class="mono" {
                                        a href=(format!("/tx/{}", tx.hash)) title=(tx.hash) { (short_hash(&tx.hash)) }
                                    }
                                    td class="nowrap muted" {
                                        @if tx.coinbase { "coinbase" }
                                        @else if let Some(rt) = &tx.rct_type { (rt) }
                                        @else { "—" }
                                    }
                                    td class="num" { @if let Some(r) = tx.ring_size { (r) } @else { "—" } }
                                    td class="num nowrap" {
                                        @if let (Some(i), Some(o)) = (tx.inputs, tx.outputs) { (i) " / " (o) } @else { "—" }
                                    }
                                    td class="num nowrap" { @if let Some(f) = &tx.fee_xmr { (f) " XMR" } @else { "—" } }
                                    td class="num nowrap" { @if tx.size > 0 { (crate::format::format_bytes(tx.size)) } @else { "—" } }
                                }
                            }
                        }
                    }
                }
            }
        }

        section class="panel" {
            h2 class="panel-title" { "Header" }
            dl class="kv kv-wide" {
                dt { "Previous block" }
                dd {
                    @if let Some(prev) = block.prev_height {
                        a class="mono" href=(format!("/block/{prev}")) { (h.prev_hash) }
                    } @else {
                        span class="mono" { (h.prev_hash) }
                    }
                }
                dt { "Cumulative difficulty" }
                dd class="mono" { (commas_str(&h.cumulative_difficulty)) }
                dt { "Orphan" }
                dd { @if h.orphan_status { "yes" } @else { "no" } }
            }
        }
    };
    HtmlPage::ok(layout(
        &format!("Block {}", h.height),
        network,
        "home",
        tools_enabled,
        content,
    ))
}

fn tx_detail_body(
    tx: &TxDetail,
    network: Option<&str>,
    tools_enabled: bool,
    show_tools: bool,
) -> Html {
    let _ = network;
    html! {
        @if tx.pruned_partial {
            p class="notice warn" { "This node returned incomplete transaction data (it may be pruned). Some fields are unavailable." }
        }
        @if tx.in_pool {
            p class="notice" { "This transaction is currently in the mempool and is not yet mined." }
        }
        @if tx.double_spend_seen {
            p class="notice warn" { "The daemon reports a potential double spend for this transaction." }
        }
        @if tx.coinbase {
            p class="notice" { "Coinbase (miner reward) transaction." }
        }
        @let block_stat = match tx.block_height {
            Some(h) => format!("#{h}"),
            None if tx.in_pool => "mempool".into(),
            None => "—".into(),
        };
        @let conf_stat = match tx.confirmations {
            Some(c) => c.to_string(),
            None if tx.in_pool => "0".into(),
            None => "—".into(),
        };
        div class="stat-grid" {
            (stat("Block", &block_stat, None))
            (stat("Confirmations", &conf_stat, tx.timestamp_utc.as_deref()))
            (stat("Fee", &match &tx.fee_xmr { Some(f) => format!("{f} XMR"), None => "—".into() }, tx.fee_atomic.as_deref()))
            (stat(if tx.pruned_partial { "Available data" } else { "Size" }, &format!("{} B", tx.size), tx.weight.map(|w| format!("weight {w}")).as_deref()))
            (stat("Version", &tx.version.to_string(), Some(&format!("unlock {}", tx.unlock_time))))
            (stat("RingCT", &match &tx.rct_type { Some(t) => format!("{t} ({})", tx.rct_type_code.unwrap_or(0)), None => "—".into() }, None))
        }

        section class="panel" {
            h2 class="panel-title" { "Overview" }
            dl class="kv kv-wide" {
                dt { "Transaction hash" }
                dd class="mono break" { (tx.hash) }
                dt { "Block height" }
                dd {
                    @if let Some(h) = tx.block_height {
                        a class="mono" href=(format!("/block/{h}")) { "#" (h) }
                    } @else { (block_stat) }
                }
                dt { "Timestamp" }
                dd { @if let Some(t) = &tx.timestamp_utc { (t) } @else { "—" } }
                dt { "Transaction public key" }
                dd class="mono break" { @if let Some(k) = &tx.tx_pubkey { (k) } @else { "—" } }
                @if !tx.additional_pubkeys.is_empty() {
                    dt { "Additional public keys" }
                    dd class="mono break" {
                        @for (i, k) in tx.additional_pubkeys.iter().enumerate() {
                            @if i > 0 { br; }
                            (k)
                        }
                    }
                }
                @if let Some(pid) = &tx.payment_id {
                    dt { "Payment ID" }
                    dd class="mono break" { (pid) }
                }
                @if let Some(pid) = &tx.encrypted_payment_id {
                    dt { "Encrypted payment ID" }
                    dd class="mono break" { (pid) " (ciphertext)" }
                }
                @if tx.extra_fields.is_empty() {
                    dt { "Extra field" }
                    dd class="mono break" { @if tx.extra_hex.is_empty() { "—" } @else { (tx.extra_hex) } }
                } @else {
                    dt { "Extra fields" }
                    dd {
                        div class="table-wrap" {
                            table class="compact" {
                                tbody {
                                    @for f in &tx.extra_fields {
                                        tr {
                                            td class="muted nowrap" { (f.kind) }
                                            td class="mono break" { (f.value) }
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
            h2 class="panel-title" { "Inputs (" (tx.inputs.len()) ")" }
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
                            dd class="mono break" { @if let Some(ki) = &input.key_image { (ki) } @else { "—" } }
                            dt { "Ring size" }
                            dd { (input.ring_indices.len()) }
                            dt { "Amount" }
                            dd class="muted" {
                                @if input.amount_atomic == "0" && tx.version > 1 { "encrypted (RingCT)" }
                                @else { (input.amount_atomic) " atomic units" }
                            }
                        }
                        @if input.key_offsets.is_empty() {
                            p class="empty" { "No ring members." }
                        } @else if !tx.ring_lookup_available {
                            p class="notice" {
                                "Ring member details are unavailable on this node. Global indices: "
                                span class="mono break" { (join_u64(&input.ring_indices)) }
                            }
                        } @else {
                            div class="table-wrap" {
                                table class="compact ring-table" {
                                    thead {
                                        tr {
                                            th { "#" }
                                            th class="num" { "Global index" }
                                            th { "Block" }
                                            th class="num" { "Age" }
                                            th { "Transaction" }
                                            th { "Public key" }
                                            th class="num" { "Unlocked" }
                                        }
                                    }
                                    tbody {
                                        @for (mi, m) in input.ring_members.iter().enumerate() {
                                            tr {
                                                td class="muted" { (mi) }
                                                td class="num mono" { (m.index) }
                                                td class="mono nowrap" {
                                                    @if let Some(h) = m.height { a href=(format!("/block/{h}")) { (h) } } @else { "—" }
                                                }
                                                td class="num nowrap muted" {
                                                    @if let Some(a) = m.age_blocks { "−" (commas(a as u128)) } @else { "—" }
                                                }
                                                td class="mono" title=[m.txid.as_deref()] {
                                                    @if let Some(t) = &m.txid { a href=(format!("/tx/{t}")) { (short_hash(t)) } } @else { "—" }
                                                }
                                                td class="mono break" title=[m.key.as_deref()] {
                                                    @if let Some(k) = &m.key { (k) } @else { "—" }
                                                }
                                                td class="num" {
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

        section class="panel" {
            h2 class="panel-title" { "Outputs (" (tx.outputs.len()) ")" }
            @if tx.outputs.is_empty() {
                p class="empty" { "No output data available." }
            } @else {
                div class="table-wrap" {
                    table {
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
                                    td class="num muted" { (out.index) }
                                    td class="mono break" { (out.public_key) }
                                    td class="mono" { @if let Some(vt) = out.view_tag { (format!("{vt:02x}")) } @else { "—" } }
                                    td class="num nowrap" {
                                        @if let Some(a) = &out.amount_xmr { (a) " XMR" } @else { span class="muted" { "encrypted" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        @if show_tools && tools_enabled && !tx.hash.is_empty() {
            section class="panel tools-on-tx" {
                h2 class="panel-title" { "Verify this transaction" }
                p class="notice" {
                    "These tools send the value you enter to this server in a POST body. It is never stored, cached, or logged. Never enter a seed or private spend key."
                }
                details class="tool-details" {
                    summary { "Decode outputs (address + private view key)" }
                    form class="tool-form" method="post" action="/tools/decode-outputs" autocomplete="off" {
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
                    form class="tool-form" method="post" action="/tools/prove-payment" autocomplete="off" {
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
                p class="small muted" { a href=(format!("/tools?tx={}", tx.hash)) { "Open in Tools" } }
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

pub fn tx_page(tx: &TxDetail, network: Option<&str>, tools_enabled: bool) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" {
                    "Transaction "
                    @if tx.in_pool { span class="badge" { "mempool" } }
                    @if tx.double_spend_seen { span class="badge badge-warn" { "double spend seen" } }
                }
                h1 class="hash-title mono break" { (tx.hash) }
            }
            div class="actions" {
                @if tx.raw_available {
                    a class="btn btn-ghost" href=(format!("/tx/{}/raw", tx.hash)) { "Raw hex" }
                }
                @if tools_enabled {
                    a class="btn btn-ghost" href=(format!("/tools?tx={}", tx.hash)) { "Tools" }
                }
            }
        }
        (tx_detail_body(tx, network, tools_enabled, true))
    };
    HtmlPage::ok(layout(
        &format!("Tx {}", short_hash(&tx.hash)),
        network,
        if tx.in_pool { "mempool" } else { "home" },
        tools_enabled,
        content,
    ))
}

pub fn mempool_page(mp: &MempoolView, network: Option<&str>, tools_enabled: bool) -> HtmlPage {
    let sort_link = |col: &str, label: &str| -> Html {
        let active = mp.sort == col;
        let next_order = if active && mp.order == "desc" {
            "asc"
        } else {
            "desc"
        };
        let arrow = if active {
            if mp.order == "desc" { " ↓" } else { " ↑" }
        } else {
            ""
        };
        let mut href = format!("/mempool?sort={col}&order={next_order}");
        if !mp.filter.is_empty() {
            href.push_str(&format!("&q={}", crate::format::percent_encode(&mp.filter)));
        }
        html! {
            a class=(if active { "sort-active" } else { "" }) href=(href) { (label) (arrow) }
        }
    };

    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Unconfirmed transactions" }
                h1 { "Mempool" }
            }
        }
        div class="stat-grid" {
            (stat("Transactions", &mp.stats.txs_total.to_string(), Some(&format!("showing {} · {} hashes in pool", mp.txs.len(), mp.total_hashes))))
            (stat("Bytes", &crate::format::format_bytes(mp.stats.bytes_total), Some(&format!("median {} B", mp.stats.bytes_med))))
            (stat("Total fees", &format!("{} XMR", crate::format::format_xmr(mp.stats.fee_total as u128)), None))
            (stat("Oldest", &if mp.stats.oldest > 0 { crate::format::format_age(mp.stats.oldest, crate::format::now_unix()) } else { "—".into() }, None))
        }
        @if mp.truncated {
            p class="notice warn" { "Loaded " (mp.fetched_txs) " transactions from the first 250 matching hashes. Sorting applies to these transactions." }
        }
        @if let Some(w) = &mp.warning {
            p class="notice warn" { (w) }
        }
        @if !mp.received_time_available && !mp.txs.is_empty() {
            p class="notice" { "Receive times are not exposed by this node's RPC mode." }
        }
        section class="panel" {
            div class="panel-head" {
                h2 class="panel-title" { "Pending transactions" }
                form class="inline-filter" method="get" action="/mempool" {
                    input type="hidden" name="sort" value=(mp.sort);
                    input type="hidden" name="order" value=(mp.order);
                    input type="search" name="q" value=(mp.filter) placeholder="Filter by hash prefix" aria-label="Filter mempool by transaction hash prefix" autocomplete="off" spellcheck="false";
                    button type="submit" { "Filter" }
                }
            }
            @if mp.txs.is_empty() {
                p class="empty" {
                    @if mp.warning.is_some() { "Transaction list unavailable." } @else if mp.filter.is_empty() { "The mempool is empty." } @else { "No pending transactions match this filter." }
                }
            } @else {
                div class="table-wrap" {
                    table {
                        thead {
                            tr {
                                th { "Transaction" }
                                th class="num" { (sort_link("fee", "Fee")) }
                                th class="num" { (sort_link("fee_rate", "Fee rate")) }
                                th class="num" { (sort_link("size", "Size")) }
                                th class="num" { "Ring" }
                                th class="num" { "In / Out" }
                                th { (sort_link("time", "Seen")) }
                            }
                        }
                        tbody {
                            @for tx in &mp.txs {
                                tr {
                                    td class="mono" {
                                        a href=(format!("/tx/{}", tx.hash)) title=(tx.hash) { (short_hash(&tx.hash)) }
                                        @if tx.double_spend_seen { " " span class="tag warn" { "double spend" } }
                                    }
                                    td class="num nowrap" { (tx.fee_xmr) " XMR" }
                                    td class="num nowrap mono" { (tx.fee_per_kb_xmr) " XMR/kB" }
                                    td class="num nowrap" { (crate::format::format_bytes(tx.size)) }
                                    td class="num" { @if let Some(r) = tx.ring_size { (r) } @else { "—" } }
                                    td class="num nowrap" {
                                        @if let (Some(i), Some(o)) = (tx.inputs, tx.outputs) { (i) " / " (o) } @else { "—" }
                                    }
                                    td class="nowrap muted" { @if let Some(a) = &tx.age_display { (a) } @else { "—" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    HtmlPage::ok(layout(
        "Mempool",
        network,
        "mempool",
        tools_enabled,
        content,
    ))
}

pub fn altblocks_page(
    view: &AltblocksView,
    network: Option<&str>,
    tools_enabled: bool,
) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Alternative chains" }
                h1 { "Alt blocks" }
            }
        }
        @if view.available && let Some(reason) = &view.reason { p class="notice warn" { (reason) } }
        @if !view.available {
            p class="notice warn" {
                @if let Some(r) = &view.reason { (r) } @else { "Alt block data is unavailable." }
                " Set MONEROD_UNRESTRICTED_URL to enable this page."
            }
        } @else if view.total == 0 {
            section class="panel" {
                p class="empty" { "No alternative blocks are currently known by this node." }
            }
        } @else {
            p class="muted small" { "Showing " (view.blocks.len()) " of " (view.total) " known alternative blocks." }
            section class="panel" {
                div class="table-wrap" {
                    table {
                        thead {
                            tr {
                                th class="num" { "Height" }
                                th { "Hash" }
                                th { "Previous" }
                                th class="num" { "Txs" }
                                th class="num" { "Weight" }
                                th { "Age" }
                            }
                        }
                        tbody {
                            @for b in &view.blocks {
                                tr {
                                    td class="num mono" { @if b.height > 0 { a href=(format!("/block/{}", b.hash)) { (b.height) } } @else { "—" } }
                                    td class="mono" title=(b.hash) { a href=(format!("/block/{}", b.hash)) { (short_hash(&b.hash)) } }
                                    td class="mono" title=(b.prev_hash) { (short_hash(&b.prev_hash)) }
                                    td class="num" { (b.num_txes) }
                                    td class="num nowrap" { (commas(b.block_weight as u128)) }
                                    td class="nowrap muted" title=(b.timestamp_utc) { (b.age_display) }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    HtmlPage::ok(layout(
        "Alt blocks",
        network,
        "altblocks",
        tools_enabled,
        content,
    ))
}

pub fn tools_page(network: Option<&str>, prefill_tx: Option<&str>) -> HtmlPage {
    let txval = prefill_tx.unwrap_or("");
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Private checks, server-side" }
                h1 { "Tools" }
            }
        }
        p class="notice" {
            "monero-prism runs these checks on the explorer's server because it ships no JavaScript. Values you submit are sent in a POST body, never in a URL, and are never logged, cached, or stored by this explorer. Only submit a private view key or transaction key to an instance you trust. Never enter a seed, mnemonic, or private spend key."
        }
        section class="panel" {
            h2 class="panel-title" { "Decode outputs" }
            p class="muted small" { "Find outputs and decrypt their amounts. For a subaddress, use the account's root private view key." }
            form class="tool-form" method="post" action="/tools/decode-outputs" autocomplete="off" {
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
            form class="tool-form" method="post" action="/tools/prove-payment" autocomplete="off" {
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
            form class="tool-form" method="post" action="/tools/raw-tx" autocomplete="off" {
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

pub fn decode_result_page(result: &DecodeResult, network: Option<&str>) -> HtmlPage {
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
                a class="btn btn-ghost" href="/tools" { "← Tools" }
                a class="btn btn-ghost" href=(format!("/tx/{}", result.tx_hash)) { "Transaction" }
            }
        }
        div class="stat-grid" {
            (stat("Matched outputs", &result.matched_count.to_string(), Some(&format!("of {}", result.outputs.len()))))
            (stat(if incomplete { "Verified subtotal" } else { "Total received" }, &format!("{} XMR", result.total_xmr), Some(&result.total_atomic)))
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
                dd class="mono break" { a href=(format!("/tx/{}", result.tx_hash)) { (result.tx_hash) } }
                dt { "Address" }
                dd class="mono break" { (result.address) }
                dt { "Transaction public key" }
                dd class="mono break" { @if let Some(k) = &result.tx_pubkey { (k) } @else { "—" } }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Outputs" }
            div class="table-wrap" {
                table {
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
                                td class="num muted" { (out.index) }
                                td class="mono break" { (out.public_key) }
                                td {
                                    @if out.matched {
                                        span class="tag ok" { "yes" }
                                    } @else if result.tx_pubkey.is_none() {
                                        span class="muted" { "unknown" }
                                    } @else {
                                        span class="muted" { "no" }
                                    }
                                }
                                td class="num nowrap" {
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

pub fn prove_result_page(result: &ProveResult, network: Option<&str>) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Prove payment" }
                h1 { @if result.found { "Payment verified" } @else if !result.outputs.is_empty() { "Payment ID not verified" } @else { "No matching outputs" } }
            }
            div class="actions" {
                a class="btn btn-ghost" href="/tools" { "← Tools" }
                a class="btn btn-ghost" href=(format!("/tx/{}", result.tx_hash)) { "Transaction" }
            }
        }
        @if result.found {
            p class="notice ok" { "This transaction contains " strong { (result.total_xmr) " XMR" } " for the supplied address." @if result.payment_id_matches == Some(true) { " The integrated payment ID matches." } }
        } @else if !result.outputs.is_empty() {
            p class="notice warn" { "The outputs match the underlying address, but the integrated payment ID is missing or does not match." }
        } @else {
            p class="notice warn" { "No outputs in this transaction were proven to belong to the supplied address with this transaction key." }
        }
        div class="stat-grid" {
            (stat("Total", &format!("{} XMR", result.total_xmr), Some(&result.total_atomic)))
            (stat("Matched outputs", &result.outputs.len().to_string(), None))
            (stat("Confirmations", &result.confirmations.map(|c| c.to_string()).unwrap_or_else(|| "0".into()), Some(if result.in_pool { "in mempool" } else { "confirmed" })))
            (stat("Address type", &result.address_type, Some(&result.network)))
        }
        section class="panel" {
            h2 class="panel-title" { "Details" }
            dl class="kv kv-wide" {
                dt { "Transaction" }
                dd class="mono break" { a href=(format!("/tx/{}", result.tx_hash)) { (result.tx_hash) } }
                dt { "Recipient" }
                dd class="mono break" { (result.address) }
                dt { "Block height" }
                dd {
                    @if let Some(h) = result.block_height {
                        a class="mono" href=(format!("/block/{h}")) { "#" (h) }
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
                    table {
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
                                    td class="num muted" { (out.index) }
                                    td class="mono break" { (out.public_key) }
                                    td class="num nowrap" { (out.amount_xmr) " XMR" }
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

pub fn raw_tx_result_page(tx: &TxDetail, network: Option<&str>) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Local decode · not checked against the chain" }
                h1 class="hash-title mono break" { (tx.hash) }
            }
            div class="actions" {
                a class="btn btn-ghost" href="/tools" { "← Tools" }
            }
        }
        (tx_detail_body(tx, network, false, false))
    };
    HtmlPage::ok(layout("Raw transaction", network, "tools", true, content))
}

pub fn error_page(
    status: StatusCode,
    title: &str,
    message: &str,
    network: Option<&str>,
    tools_enabled: bool,
) -> HtmlPage {
    let content = html! {
        section class="panel error-panel" {
            p class="eyebrow" { (status.as_u16()) }
            h1 { (title) }
            p class="lede" { (message) }
            p { a class="btn btn-ghost" href="/" { "← Back to blocks" } }
        }
    };
    HtmlPage::status(status, layout(title, network, "", tools_enabled, content))
}

pub fn api_docs_page(
    network: Option<&str>,
    restricted: Option<bool>,
    extra_available: bool,
    tools_enabled: bool,
) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Read-only JSON" }
                h1 { "API" }
            }
        }
        p class="lede" { "Every endpoint returns application/json with conventional HTTP status codes and no wrapper envelope. No authentication, no secret-bearing tool endpoints, and no write operations." }
        section class="panel" {
            h2 class="panel-title" { "Conventions" }
            dl class="kv kv-wide" {
                dt { "Base path" }
                dd class="mono" { "/api/v1" }
                dt { "Errors" }
                dd class="mono" { r#"{"error": {"code": "...", "message": "..."}}"# }
                dt { "Status codes" }
                dd { "200 OK · 400 invalid argument · 404 not found · 502 daemon unreachable or unusable · 503 unsupported on this node" }
                dt { "Amounts" }
                dd { "Atomic piconero amounts are strings; XMR is a decimal string. 1 XMR = 1,000,000,000,000 piconero." }
                dt { "Deployment" }
                dd {
                    @if let Some(net) = network { (net) } @else { "unknown" }
                    @if let Some(r) = restricted {
                        " · " @if r { "restricted RPC" } @else { "unrestricted RPC" }
                    }
                    " · " @if extra_available { "unrestricted endpoint configured" } @else { "no unrestricted endpoint" }
                }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Endpoints" }
            div class="table-wrap" {
                table {
                    thead {
                        tr {
                            th { "Method" }
                            th { "Path" }
                            th { "Description" }
                        }
                    }
                    tbody {
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/networkinfo" } td { "Height, difficulty, hashrate, reward, mempool and node stats." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/feeestimate" } td { "Base fee and fee tiers in atomic units per byte and XMR per kB." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/blocks?page=&limit=" } td { "Recent block headers, newest first. limit defaults to 25, max 50." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/blocks/{start}/{end}" } td { "Inclusive block header range. At most 100 blocks." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/block/{height-or-hash}" } td { "One block header with transaction summaries." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/tx/{hash}" } td { "One transaction with inputs, outputs, extra fields and ring members." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/transactions?page=&limit=&offset=" } td { "Block at tip - page. Use height instead of page with next_offset to stay on one block. Limit max 50." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/rawblock/{height-or-hash}" } td { "Raw serialized block blob as hex." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/rawtransaction/{hash}" } td { "Raw serialized transaction as hex, when the node holds it." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/mempool?sort=&order=&q=&limit=" } td { "First 250 hashes matching q, then sort=fee_rate|fee|size|time, order=asc|desc, limit max 250." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/search/{query}" } td { "Resolve a block height, block hash or transaction hash." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/version" } td { "Explorer and API version." } }
                    }
                }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Also" }
            p class="small muted" {
                "GET " a class="mono" href="/health" { "/health" } " reports daemon readiness and cache counters. GET /live checks process liveness. Verification tools are HTML-only because they accept secrets."
            }
        }
    };
    HtmlPage::ok(layout("API", network, "api", tools_enabled, content))
}
