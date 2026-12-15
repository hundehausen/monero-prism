pub mod charts;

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
    refresh_seconds: Option<u16>,
}

impl HtmlPage {
    pub fn ok(markup: Html) -> HtmlPage {
        Self::status(StatusCode::OK, markup)
    }

    fn with_refresh(mut self, seconds: Option<u16>) -> Self {
        self.refresh_seconds = seconds;
        self
    }
    pub fn status(status: StatusCode, markup: Html) -> HtmlPage {
        HtmlPage {
            status,
            body: markup.into_string(),
            cache: "no-store",
            refresh_seconds: None,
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
        if let Some(seconds) = self.refresh_seconds {
            resp.headers_mut()
                .insert("refresh", HeaderValue::from(seconds));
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

#[derive(Clone)]
pub struct Node {
    pub name: String,
    pub restricted: bool,
    pub extra: bool,
    pub offline: bool,
    pub synced: bool,
    pub public_mode: bool,
    pub degraded: bool,
}

impl From<&NetworkView> for Node {
    fn from(net: &NetworkView) -> Self {
        Self {
            name: net.network.clone(),
            restricted: net.restricted.unwrap_or(false),
            extra: net.unrestricted_available.unwrap_or(false),
            offline: net.offline.unwrap_or(false),
            synced: net.synchronized.unwrap_or(false),
            public_mode: net.public_mode,
            degraded: net.service_degraded,
        }
    }
}

fn layout(
    title: &str,
    network: Option<Node>,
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
                link rel="stylesheet" href="/static/style.css?v=5";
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
                            @if let Some(net) = &network {
                                span class="badge" { (net.name) }
                            }
                        }
                        nav class="nav" aria-label="Primary" {
                            a class=(nav_class(active == "home")) href="/" { "Blocks" }
                            a class=(nav_class(active == "mempool")) href="/mempool" { "Mempool" }
                            a class=(nav_class(active == "charts")) href="/charts" { "Charts" }
                            @if network.as_ref().is_some_and(|n| n.extra) {
                                a class=(nav_class(active == "altblocks")) href="/altblocks" { "Alt blocks" }
                            }
                            @if tools_enabled {
                                a class=(nav_class(active == "tools")) href="/tools" { "Tools" }
                            }
                            a class=(nav_class(active == "api")) href="/api" { "API" }
                        }
                    }
                    div class="search-row" {
                        form class="search" method="get" action="/search" role="search" {
                            input type="search" name="q" placeholder="Block height or hash, tx hash" autocomplete="off" spellcheck="false" aria-label="Search by block height, block hash or transaction hash";
                            button type="submit" { "Search" }
                        }
                    }
                }
                main id="main" class="container" {
                    @if let Some(n) = &network {
                        @if n.public_mode {
                            @if n.degraded {
                                p class="notice warn" { "The explorer is temporarily unavailable or catching up. Recent data may be missing." }
                            }
                        } @else if n.offline {
                            p class="notice warn" { "Node offline. Blocks and confirmations may be out of date." }
                        } @else if !n.synced {
                            p class="notice warn" { "Node syncing. Recent blocks and transactions may be missing." }
                        }
                    }
                    (content)
                }
                footer class="site-footer" {
                    div class="footer-inner" {
                        span { "monero-prism v" (VERSION)
                            @if !network.as_ref().is_some_and(|n| n.public_mode) {
                                @if let Some(n) = &network {
                                    " · " (match (n.restricted,n.extra) {
                                        (true,true) => "Restricted + unrestricted RPC",
                                        (true,false) => "Restricted RPC",
                                        _ => "Unrestricted RPC",
                                    })
                                }
                            }
                        }
                        span { "No JavaScript · No tracking or cookies · No external assets" }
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

fn pager(prev: Option<String>, next: Option<String>, page: u64, last: u64) -> Html {
    html! {
        nav class="pager" aria-label="Block pages" {
            @if let Some(href) = prev {
                a class="btn btn-ghost" href="/" { "First" }
                a class="btn btn-ghost" rel="prev" href=(href) { "Newer" }
            } @else {
                span class="btn btn-ghost disabled" { "First" }
                span class="btn btn-ghost disabled" { "Newer" }
            }
            span class="pager-label muted" { (commas(page as u128 + 1)) " / " (commas(last as u128 + 1)) }
            @if let Some(href) = next {
                a class="btn btn-ghost" rel="next" href=(href) { "Older" }
                a class="btn btn-ghost" href=(format!("/page/{last}")) { "Last" }
            } @else {
                span class="btn btn-ghost disabled" { "Older" }
                span class="btn btn-ghost disabled" { "Last" }
            }
        }
    }
}

fn blocks_table(blocks: &[HeaderView]) -> Html {
    html! {
        div class="table-wrap" {
            table class="blocks" {
                thead {
                    tr {
                        th class="num" { "Height" }
                        th class="secondary" { "Hash" }
                        th class="num" { "Txs" }
                        th class="num secondary" { "Weight" }
                        th class="num secondary" { "Reward (XMR)" }
                        th class="num" { "Age" }
                        th class="mobile" { "More" }
                    }
                }
                tbody {
                    @for b in blocks {
                        tr {
                            td class="num mono nowrap" {
                                a href=(format!("/block/{}", b.height)) { (commas(b.height as u128)) }
                            }
                            td class="mono secondary" title=(b.hash) {
                                a href=(format!("/block/{}", b.hash)) { (short_hash(&b.hash)) }
                            }
                            td class="num" { (b.num_txes) }
                            td class="num secondary" { (commas(b.block_weight as u128)) }
                            td class="num secondary" { (b.reward_xmr) }
                            td class="num muted" title=(b.timestamp_utc) { (b.age_display) }
                            td class="mobile" {
                                details {
                                    summary aria-label=(format!("Details for block {}", b.height)) {}
                                    div class="row-info" {
                                        a class="mono break" href=(format!("/block/{}", b.hash)) { (b.hash) }
                                        br; "Weight " (commas(b.block_weight as u128)) " · " (b.reward_xmr) " XMR"
                                        br; (b.timestamp_utc)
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

fn refresh_controls(interval: Option<u16>, toggle_url: &str) -> Html {
    html! {
        div class="refresh" {
            span { "Updated " (crate::format::format_utc(crate::format::now_unix())) }
            a class="btn btn-ghost" href="" { "↻ Refresh" }
            @if !toggle_url.is_empty() {
                a class="btn btn-ghost" href=(toggle_url) {
                    @if let Some(seconds) = interval {
                        "Pause (" (seconds) "s)"
                    } @else {
                        "Auto-refresh"
                    }
                }
            }
        }
    }
}

fn block_averages(blocks: &[HeaderView], live: bool) -> Html {
    let (Some(newest), Some(oldest)) = (blocks.first(), blocks.last()) else {
        return html! {};
    };
    let count = blocks.len() as u128;
    let txs: u128 = blocks.iter().map(|b| u128::from(b.num_txes)).sum();
    let bytes: u128 = blocks.iter().map(|b| u128::from(b.block_size)).sum();
    let seconds = newest
        .timestamp
        .checked_sub(oldest.timestamp)
        .and_then(|elapsed| elapsed.checked_div(newest.height.saturating_sub(oldest.height)));
    html! {
        details class="network-stats" open[live] {
            summary { "Network averages · latest " (count) @if count == 1 { " block" } @else { " blocks" } }
            dl class="kv" {
                dt { "Block time" }
                dd { @if let Some(s) = seconds { (s) " s" } @else { "—" } }
                dt { "Txs per block" }
                dd { (format!("{:.1}", txs as f64 / count as f64)) }
                dt { "Block size" }
                dd { (crate::format::format_bytes((bytes / count) as u64)) }
            }
        }
    }
}

pub fn home_page(
    net: &NetworkView,
    blocks: &[HeaderView],
    pending: &[String],
    (page, prev_page, next_page): (u64, Option<u64>, Option<u64>),
    live: bool,
    tools_enabled: bool,
) -> HtmlPage {
    let interval = live.then_some(30);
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
        div class="panel-head" {
            h1 class="overview" { "Monero " (net.network) }
            @if !net.public_mode && net.synchronized == Some(true) && net.offline != Some(true) {
                span class="sync" { "Synchronized" }
            }
            (refresh_controls(interval, if page != 0 { "" } else if live { "/" } else { "/?live=1" }))
        }
        div class="stat-grid" {
            a href=(format!("/block/{}",net.height)) {
                (stat("Block height", &commas(net.height as u128), Some(&net.tip_age_display)))
            }
            (stat("Hashrate", &net.hashrate_display, Some(&format!("{}s target",net.target_block_time))))
            a href="/mempool" {
                (stat("Mempool", &format!("{} pending", net.mempool_txs), net.mempool_bytes.map(crate::format::format_bytes).as_deref()))
            }
            @if let Some(fee) = &net.fee_base_per_byte {
                (stat("Base fee", &commas_str(fee), Some("Piconero / byte")))
            }
        }

        div class="grid-2" {
            section class="panel block-list" {
                div class="panel-head" {
                    h2 class="panel-title" { (page_label) }
                    span class="muted small" { "newest first" }
                }
                @if blocks.is_empty() {
                    p class="empty" { "No blocks on this page." }
                } @else {
                    (blocks_table(blocks))
                }
                (pager(prev_href, next_href, page, net.height / crate::chain::BLOCKS_PER_PAGE))
            }

            section class="panel pool-preview" {
                div class="panel-head" {
                    h2 class="panel-title" { "Pending transactions" }
                    a class="small" href="/mempool" { "View all →" }
                }
                @if net.mempool_txs == 0 {
                    p class="empty" { "The mempool is empty." }
                } @else {
                    @for hash in pending.iter().filter(|h| crate::format::valid_hash(h)).take(3) {
                        a class="pending-link mono" title=(hash) href=(format!("/tx/{hash}")) { (short_hash(hash)) }
                    }
                    dl class="kv" {
                        @if let Some(fee) = &net.mempool_fee_xmr {
                            dt { "Total fees" }
                            dd { (fee) " XMR" }
                        }
                        @if let Some(age) = &net.mempool_oldest_age {
                            dt { "Oldest" }
                            dd { (age) }
                        }
                    }
                }
            }
            div class="stack" {
                (panel("Network", html! {
                    dl class="kv" {
                        dt { "Difficulty" }
                        dd { (commas_str(&net.difficulty)) }
                        dt { "Reward" }
                        dd { (net.block_reward_xmr) " XMR" }
                        dt { "Block weight" }
                        dd { (commas(net.block_weight as u128)) }
                        @if !net.public_mode && net.unrestricted_available == Some(true) {
                            dt { "Peers" }
                            dd { (net.peer_count.unwrap_or(0)) " (" (net.incoming_connections.unwrap_or(0)) " in / " (net.outgoing_connections.unwrap_or(0)) " out)" }
                        }
                        @if !net.public_mode {
                            @if let Some(v) = &net.node_version {
                                dt { "Node version" }
                                dd { (v) }
                            }
                            @if let Some(_size) = net.database_size.filter(|size| *size > 0) {
                                dt { "Database" }
                                dd { (net.database_size_display.as_deref().unwrap_or("—")) }
                            }
                        }
                        dt { "Total txs" }
                        dd { (commas(net.tx_count as u128)) }
                    }
                    @if page == 0 {
                        (block_averages(blocks, live))
                        a class="small" href="/charts" { "Network charts →" }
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
        Some(net.into()),
        "home",
        tools_enabled,
        content,
    ))
    .with_refresh(interval)
}

fn commas_str(decimal: &str) -> String {
    if let Ok(n) = decimal.parse::<u128>() {
        commas(n)
    } else {
        decimal.to_string()
    }
}

pub fn block_page(block: &BlockView, network: Option<Node>, tools_enabled: bool) -> HtmlPage {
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
                    table class="records" {
                        thead {
                            tr {
                                th { "Transaction" }
                                th { "Type" }
                                th class="num" { "Ring" }
                                th class="num" { "In / Out" }
                                th class="num" { "Fee (XMR)" }
                                th class="num" { "Size" }
                            }
                        }
                        tbody {
                            @for tx in &block.txs {
                                tr {
                                    td class="mono" {
                                        a href=(format!("/tx/{}", tx.hash)) title=(tx.hash) { (short_hash(&tx.hash)) }
                                    }
                                    td data-label="Type" class="nowrap muted" {
                                        @if tx.coinbase { "coinbase" }
                                        @else if let Some(rt) = &tx.rct_type { (rt) }
                                        @else { "—" }
                                    }
                                    td data-label="Ring" class="num" { @if let Some(r) = tx.ring_size { (r) } @else { "—" } }
                                    td data-label="In / Out" class="num nowrap" {
                                        @if let (Some(i), Some(o)) = (tx.inputs, tx.outputs) { (i) " / " (o) } @else { "—" }
                                    }
                                    td data-label="Fee (XMR)" class="num nowrap" { @if let Some(f) = &tx.fee_xmr { (f) } @else { "—" } }
                                    td data-label="Size" class="num nowrap" { @if tx.size > 0 { (crate::format::format_bytes(tx.size)) } @else { "—" } }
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

fn key_notice() -> Html {
    html! {
        p class="notice warn" {
            strong { "This server receives your address and keys. " }
            "Only use an instance and connection you trust. Prism does not log or store submissions. Never enter a seed phrase or private spend key."
        }
    }
}

fn confirmation_status(tx: &TxDetail) -> Html {
    let count = if tx.in_pool {
        Some(0)
    } else {
        tx.confirmations
    };
    let target = if tx.coinbase { 60 } else { 10 };
    html! {
        section class="confirmation" {
            @if tx.in_pool {
                strong class="tag warn" { "Pending · Mempool" }
            } @else if tx.block_height.is_some() || count.is_some_and(|c| c > 0) {
                strong class="tag ok" { "Confirmed" }
            } @else {
                strong class="tag" { "Status unknown" }
            }
            @if let Some(c) = count {
                strong { (commas(c as u128)) (if c == 1 { " confirmation" } else { " confirmations" }) }
                @if tx.coinbase || tx.version > 0 {
                    progress max=(target) value=(c.min(target)) aria-label="Confirmation progress" {}
                    span class="small muted" {
                        @if tx.coinbase { "Miner reward maturity: 60 confirmations" }
                        @else { "Standard spendability: 10 confirmations" }
                        @if tx.unlock_time != 0 && !tx.coinbase { " · Additional unlock condition: " (tx.unlock_time) }
                    }
                }
            }
        }
    }
}

fn tx_detail_body(tx: &TxDetail, tools_enabled: bool, on_chain_page: bool) -> Html {
    let rate = tx
        .fee_atomic
        .as_deref()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|_| !tx.pruned_partial && tx.size > 0)
        .map(|fee| crate::format::format_xmr(fee as u128 * 1000 / tx.size as u128));
    html! {
        @if on_chain_page { (confirmation_status(tx)) }
        @if tx.pruned_partial {
            p class="notice warn" { "This node returned incomplete transaction data (it may be pruned). Some fields are unavailable." }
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
        div class="stat-grid" {
            @if on_chain_page {
                @if let Some(h) = tx.block_height {
                    a href=(format!("/block/{h}")) { (stat("Block", &block_stat, tx.timestamp_utc.as_deref())) }
                } @else { (stat("Block", &block_stat, None)) }
            }
            (stat("Fee (XMR)", tx.fee_xmr.as_deref().unwrap_or("—"), tx.fee_atomic.as_ref().map(|v| format!("{} Piconero",commas_str(v))).as_deref()))
            @if let Some(rate) = &rate { (stat("Fee rate", rate, Some("XMR / kB"))) }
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

        @if on_chain_page && tx.raw_available {
            details class="panel" {
                summary { "Raw transaction hex" }
                a href=(format!("/tx/{}/raw", tx.hash)) { "Open as plain text" }
                @if let Some(raw) = &tx.raw_hex { pre class="mono break" { (raw) } }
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
                                @else { (input.amount_atomic) " Piconero" }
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
                            details {
                                summary { "Ring members (" (input.ring_members.len()) ")" }
                                div class="table-wrap" {
                                table class="compact records ring-table" {
                                    thead {
                                        tr {
                                            th { "#" }
                                            th class="num" { "Global index" }
                                            th { "Block" }
                                            th class="num" { "Age (blocks)" }
                                            th class="num" title="Estimated at 2 minutes per block" { "Age (time)" }
                                            th { "Transaction" }
                                            th { "Public key" }
                                            th class="num" { "Unlocked" }
                                        }
                                    }
                                    tbody {
                                        @for (mi, m) in input.ring_members.iter().enumerate() {
                                            tr {
                                                td data-label="Member" class="muted" { (mi) }
                                                td data-label="Index" class="num mono" { (m.index) }
                                                td data-label="Block" class="mono nowrap" {
                                                    @if let Some(h) = m.height { a href=(format!("/block/{h}")) { (h) } } @else { "—" }
                                                }
                                                td data-label="Age (blocks)" class="num nowrap muted" {
                                                    @if let Some(a) = m.age_blocks { (commas(a as u128)) } @else { "—" }
                                                }
                                                td data-label="Age (time)" class="num nowrap muted" {
                                                    @if let Some(t) = &m.age_time { (t) } @else { "—" }
                                                }
                                                td data-label="Transaction" class="mono wide" title=[m.txid.as_deref()] {
                                                    @if let Some(t) = &m.txid { a href=(format!("/tx/{t}")) { (short_hash(t)) } } @else { "—" }
                                                }
                                                td data-label="Key" class="mono break wide" title=[m.key.as_deref()] {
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
                                    td data-label="One-time public key" class="mono break wide" { (out.public_key) }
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

        @if on_chain_page && tools_enabled && !tx.hash.is_empty() {
            section class="panel tools-on-tx" id="verify" {
                h2 class="panel-title" { "Verify this transaction" }
                (key_notice())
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

pub fn tx_page(tx: &TxDetail, network: Option<Node>, tools_enabled: bool) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" {
                    "Transaction "
                    @if tx.double_spend_seen { span class="badge badge-warn" { "double spend seen" } }
                }
                h1 class="hash-title mono break" { (tx.hash) }
            }
            div class="actions" {
                a class="btn btn-ghost" href="" { "↻ Refresh" }
                @if tools_enabled {
                    a class="btn" href="#verify" { "Verify payment" }
                }
            }
        }
        (tx_detail_body(tx, tools_enabled, true))
    };
    HtmlPage::ok(layout(
        &format!("Tx {}", short_hash(&tx.hash)),
        network,
        if tx.in_pool { "mempool" } else { "home" },
        tools_enabled,
        content,
    ))
}

pub fn mempool_page(
    mp: &MempoolView,
    network: Option<Node>,
    tools_enabled: bool,
    live: bool,
) -> HtmlPage {
    let interval = live.then_some(10);
    let pool_url = |sort: &str, order: &str, auto: bool| {
        let mut href = format!("/mempool?sort={sort}&order={order}");
        if !mp.filter.is_empty() {
            href.push_str(&format!("&q={}", crate::format::percent_encode(&mp.filter)));
        }
        if auto {
            href.push_str("&live=1");
        }
        href
    };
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
            " ↕"
        };
        let href = pool_url(col, next_order, live);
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
            (refresh_controls(interval, &pool_url(&mp.sort, &mp.order, !live)))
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
        section class="panel" {
            div class="panel-head" {
                h2 class="panel-title" { "Pending transactions" }
                form class="inline-filter" method="get" action="/mempool" {
                    input type="hidden" name="sort" value=(mp.sort);
                    input type="hidden" name="order" value=(mp.order);
                    @if live { input type="hidden" name="live" value="1"; }
                    input type="search" name="q" list="pool-hashes" value=(mp.filter) placeholder="Filter by hash prefix" aria-label="Filter mempool by transaction hash prefix" autocomplete="off" spellcheck="false";
                    datalist id="pool-hashes" {
                        @for tx in &mp.txs { option value=(tx.hash) {} }
                    }
                    button type="submit" { "Filter" }
                }
            }
            @if mp.txs.is_empty() {
                p class="empty" {
                    @if mp.warning.is_some() { "Transaction list unavailable." } @else if mp.filter.is_empty() { "The mempool is empty." } @else { "No pending transactions match this filter." }
                }
            } @else {
                div class="table-wrap" {
                    table class="records sortable" {
                        thead {
                            tr {
                                th { "Transaction" }
                                th class="num" { (sort_link("fee", "Fee (XMR)")) }
                                th class="num" { (sort_link("fee_rate", "XMR/kB")) }
                                th class="num" { (sort_link("size", "Size")) }
                                th class="num" { "Ring" }
                                th class="num" { "In / Out" }
                                @if mp.received_time_available { th class="num" { (sort_link("time", "Seen")) } }
                            }
                        }
                        tbody {
                            @for tx in &mp.txs {
                                tr {
                                    td class="mono" {
                                        a href=(format!("/tx/{}", tx.hash)) title=(tx.hash) { (short_hash(&tx.hash)) }
                                        @if tx.double_spend_seen { " " span class="tag warn" { "double spend" } }
                                    }
                                    td data-label="Fee (XMR)" class="num nowrap" { (tx.fee_xmr) }
                                    td data-label="XMR/kB" class="num nowrap" { (tx.fee_per_kb_xmr) }
                                    td data-label="Size" class="num nowrap" { (crate::format::format_bytes(tx.size)) }
                                    td data-label="Ring" class="num" { @if let Some(r) = tx.ring_size { (r) } @else { "—" } }
                                    td data-label="In / Out" class="num nowrap" {
                                        @if let (Some(i), Some(o)) = (tx.inputs, tx.outputs) { (i) " / " (o) } @else { "—" }
                                    }
                                    @if mp.received_time_available {
                                        td data-label="Seen" class="num muted" { @if let Some(a) = &tx.age_display { (a) } @else { "—" } }
                                    }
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
    .with_refresh(interval)
}

pub fn altblocks_page(
    view: &AltblocksView,
    network: Option<Node>,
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
                    table class="records" {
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
                                    td data-label="Height" class="num mono" { @if b.height > 0 { a href=(format!("/block/{}", b.hash)) { (b.height) } } @else { "—" } }
                                    td data-label="Hash" class="mono wide" title=(b.hash) { a href=(format!("/block/{}", b.hash)) { (short_hash(&b.hash)) } }
                                    td data-label="Previous" class="mono wide" title=(b.prev_hash) { (short_hash(&b.prev_hash)) }
                                    td data-label="Txs" class="num" { (b.num_txes) }
                                    td data-label="Weight" class="num nowrap" { (commas(b.block_weight as u128)) }
                                    td data-label="Age" class="num muted" title=(b.timestamp_utc) { (b.age_display) }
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
                a class="btn btn-ghost" href="/tools" { "← Tools" }
                a class="btn btn-ghost" href=(format!("/tx/{}", result.tx_hash)) { "Transaction" }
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
            (stat("Total", &format!("{} XMR", result.total_xmr), Some(&format!("{} Piconero", commas_str(&result.total_atomic)))))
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
                a class="btn btn-ghost" href="/tools" { "← Tools" }
            }
        }
        (tx_detail_body(tx, false, false))
    };
    HtmlPage::ok(layout("Raw transaction", network, "tools", true, content))
}

pub fn error_page(
    status: StatusCode,
    title: &str,
    message: &str,
    network: Option<Node>,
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
    network: Option<Node>,
    tools_enabled: bool,
    public_mode: bool,
    hide_mempool_times: bool,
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
                dd { "Piconero amounts are integer strings; XMR amounts are decimal strings. 1 XMR = 1,000,000,000,000 Piconero." }
                @if !public_mode {
                    dt { "Deployment" }
                    dd {
                        @if let Some(net) = &network {
                            (net.name) " · " @if net.restricted { "restricted RPC" } @else { "unrestricted RPC" }
                            @if net.extra { " · unrestricted endpoint available" }
                        } @else {
                            "Node unavailable"
                        }
                    }
                }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Endpoints" }
            div class="table-wrap" {
                table class="records" {
                    thead {
                        tr {
                            th { "Method" }
                            th { "Path" }
                            th { "Description" }
                        }
                    }
                    tbody {
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/networkinfo" } td { "Height, difficulty, hashrate, reward, mempool and node stats." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/feeestimate" } td { "Base fee and fee tiers in Piconero per byte and XMR per kB." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/blocks?page=&limit=" } td { "Recent block headers, newest first. limit defaults to 25, max 50." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/blocks/{start}/{end}" } td { "Inclusive block header range. At most 100 blocks." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/block/{height-or-hash}" } td { "One block header with transaction summaries." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/tx/{hash}" } td { "One transaction with inputs, outputs, extra fields and ring members." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/transactions?page=&limit=&offset=" } td { "Block at tip - page. Use height instead of page with next_offset to stay on one block. Limit max 50." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/rawblock/{height-or-hash}" } td { "Raw serialized block blob as hex." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/rawtransaction/{hash}" } td { "Raw serialized transaction as hex, when the node holds it." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/mempool?sort=&order=&q=&limit=" } td { "First 250 hashes matching q, then sort=fee_rate|fee|size" @if !hide_mempool_times { "|time" } ", order=asc|desc, limit max 250." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/search/{query}" } td { "Resolve a block height, block hash or transaction hash." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/version" } td { "Explorer and API version." } }
                    }
                }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Also" }
            p class="small muted" {
                "GET " a class="mono" href="/health" { "/health" }
                @if public_mode {
                    " reports readiness and network status. GET /live checks process liveness. Verification tools are HTML-only because they accept secrets."
                } @else {
                    " reports daemon readiness and cache counters. GET /live checks process liveness. Verification tools are HTML-only because they accept secrets."
                }
            }
        }
    };
    HtmlPage::ok(layout("API", network, "api", tools_enabled, content))
}
