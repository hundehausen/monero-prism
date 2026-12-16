use super::*;

fn pager(prev: Option<String>, next: Option<String>, page: u64, last: u64) -> Html {
    html! {
        nav class="pager" aria-label="Block pages" {
            @if let Some(href) = prev {
                a class="btn btn-ghost" href=(theme::link("/")) { "First" }
                a class="btn btn-ghost" rel="prev" href=(theme::link(href)) { "Newer" }
            } @else {
                span class="btn btn-ghost disabled" { "First" }
                span class="btn btn-ghost disabled" { "Newer" }
            }
            span class="pager-label muted" { (commas(page as u128 + 1)) " / " (commas(last as u128 + 1)) }
            @if let Some(href) = next {
                a class="btn btn-ghost" rel="next" href=(theme::link(href)) { "Older" }
                a class="btn btn-ghost" href=(theme::link(format!("/page/{last}"))) { "Last" }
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
                                a href=(theme::link(format!("/block/{}", b.height))) { (commas(b.height as u128)) }
                            }
                            td class="mono secondary" title=(b.hash) {
                                a href=(theme::link(format!("/block/{}", b.hash))) { (short_hash(&b.hash)) }
                            }
                            td class="num" { (b.num_txes) }
                            td class="num secondary" { (commas(b.block_weight as u128)) }
                            td class="num secondary" { (b.reward_xmr) }
                            td class="num muted" title=(b.timestamp_utc) { (b.age_display) }
                            td class="mobile" {
                                details {
                                    summary aria-label=(format!("Details for block {}", b.height)) {}
                                    div class="row-info" {
                                        a class="mono break" href=(theme::link(format!("/block/{}", b.hash))) { (b.hash) }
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
            a href=(theme::link(format!("/block/{}",net.height))) {
                (stat("Block height", &commas(net.height as u128), Some(&net.tip_age_display)))
            }
            (stat("Hashrate", &net.hashrate_display, Some(&format!("{}s target",net.target_block_time))))
            a href=(theme::link("/mempool")) {
                (stat("Mempool", &format!("{} pending", net.mempool_txs), net.mempool_bytes.map(crate::format::format_bytes).as_deref()))
            }
            @if let Some(fee) = &net.fee_base_per_byte {
                a href=(theme::link("/fees")) { (stat("Base fee", &commas_str(fee), Some("Piconero / byte"))) }
            }
        }

        div class="grid-2" {
            section class="panel block-list" {
                div class="panel-head" {
                    h2 class="panel-title" { (page_label) }
                    span class="muted small" { "newest first" }
                }
                @if blocks.is_empty() {
                    p class="empty" { "No blocks are available here yet. " a href=(theme::link("/")) { "Check the latest blocks" } }
                } @else {
                    (blocks_table(blocks))
                }
                (pager(prev_href, next_href, page, net.height / crate::chain::BLOCKS_PER_PAGE))
            }

            section class="panel pool-preview" {
                div class="panel-head" {
                    h2 class="panel-title" { "Pending transactions" }
                    a class="small" href=(theme::link("/mempool")) { "View all →" }
                }
                @if net.mempool_txs == 0 {
                    p class="empty" { "No pending transactions. " a href=(theme::link("/mempool?live=1")) { "Watch for new arrivals" } }
                } @else {
                    @for hash in pending.iter().filter(|h| crate::format::valid_hash(h)).take(3) {
                        a class="pending-link mono" title=(hash) href=(theme::link(format!("/tx/{hash}"))) { (short_hash(hash)) }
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
                        (network::sparklines(blocks))
                        (block_averages(blocks, live))
                        a class="small" href=(theme::link("/charts")) { "Network charts →" }
                        " · " a class="small" href=(theme::link("/mining")) { "Mining calculator" }
                    }
                }))

                @if !net.fee_tiers.is_empty() {
                    (panel("Fee estimate", html! {
                        table class="compact" {
                            thead { tr { th { "Tier" } th class="num" { "XMR / kB" } } }
                            tbody {
                                @for (i, tier) in net.fee_tiers.iter().enumerate() {
                                    tr {
                                        td { (crate::fees::priority(i)) }
                                        td class="num mono" { (tier.xmr_per_kb) }
                                    }
                                }
                            }
                        }
                        a class="small" href=(theme::link("/fees")) { "Fee calculator →" }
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

pub fn block_page(
    block: &BlockView,
    network: Option<Node>,
    tools_enabled: bool,
    private: bool,
) -> HtmlPage {
    let h = &block.header;
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Block" }
                h1 { "#" (commas(h.height as u128)) }
                p class="hash-line mono break" title="Click to select" { (h.hash) }
            }
            div class="actions" {
                @if let Some(prev) = block.prev_height {
                    a class="btn btn-ghost" href=(theme::link(format!("/block/{prev}"))) { "← Previous block" }
                }
                @if let Some(next) = block.next_height {
                    a class="btn btn-ghost" href=(theme::link(format!("/block/{next}"))) { "Next block →" }
                }
                a class="btn btn-ghost" href=(theme::link(format!("/charts?end={}", h.height))) { "Chart history" }
                @if private {
                    a class="btn btn-ghost" href=(theme::link(format!("/block/{}",h.hash))) title="Open the block hash in the address bar" { "Permalink" }
                } @else if crate::format::valid_hash(&h.hash) {
                    a class="btn btn-ghost" href=(theme::link(format!("/share/block/{}", h.hash))) { "QR code" }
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

        (fees::reward_breakdown(block))
        @if let Some(note) = &block.unavailable_note {
            p class="notice warn" { (note) }
        }

        section class="panel" {
            h2 class="panel-title" { "Transactions" }
            @if let Some(miner) = &block.miner_tx_hash {
                p class="muted small" { "Miner transaction: " a class="mono" href=(theme::link(format!("/tx/{miner}"))) { (short_hash(miner)) } }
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
                                        a href=(theme::link(format!("/tx/{}", tx.hash))) title=(tx.hash) { (short_hash(&tx.hash)) }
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
                        a class="mono" href=(theme::link(format!("/block/{prev}"))) { (h.prev_hash) }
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
    HtmlPage::ok(layout_with_search(
        &if private {
            "Search result".into()
        } else {
            format!("Block {}", h.height)
        },
        network,
        "home",
        tools_enabled,
        content,
        private.then_some(&h.hash),
    ))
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
                                    td data-label="Height" class="num mono" { @if b.height > 0 { a href=(theme::link(format!("/block/{}", b.hash))) { (b.height) } } @else { "—" } }
                                    td data-label="Hash" class="mono wide" title=(b.hash) { a href=(theme::link(format!("/block/{}", b.hash))) { (short_hash(&b.hash)) } }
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
