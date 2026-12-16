use super::*;

pub fn mempool_page(
    mp: &MempoolView,
    network: Option<Node>,
    tools_enabled: bool,
    live: bool,
) -> HtmlPage {
    let interval = live.then_some(10);
    let pool_href = |sort: &str, order: &str, auto: bool, page: usize| {
        let mut href = format!("/mempool?sort={sort}&order={order}");
        if !mp.filter.is_empty() {
            href.push_str(&format!("&q={}", crate::format::percent_encode(&mp.filter)));
        }
        if auto {
            href.push_str("&live=1");
        }
        if page > 0 {
            href.push_str(&format!("&page={page}"));
        }
        href
    };
    let pool_url = |sort: &str, order: &str, auto: bool, page: usize| {
        theme::link(pool_href(sort, order, auto, page))
    };
    let sort_state = |col: &str| -> Option<&'static str> {
        (mp.sort == col).then_some(if mp.order == "desc" {
            "descending"
        } else {
            "ascending"
        })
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
        let href = pool_url(col, next_order, live, 0);
        let action = if next_order == "desc" {
            "descending"
        } else {
            "ascending"
        };
        let aria_label = format!("Sort by {label}, {action}");
        html! {
            a class=(if active { "sort-active" } else { "" }) aria-label=(aria_label) href=(href) { (label) (arrow) }
        }
    };

    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Unconfirmed transactions" }
                h1 { "Mempool" }
            }
            (refresh_controls(interval, &pool_href(&mp.sort, &mp.order, !live, mp.page)))
        }
        div class="stat-grid" {
            (stat("Transactions", &mp.stats.txs_total.to_string(), Some(&format!("showing {} · {} hashes in pool", mp.txs.len(), mp.total_hashes))))
            (stat("Bytes", &crate::format::format_bytes(mp.stats.bytes_total), Some(&format!("median {} B", mp.stats.bytes_med))))
            (stat("Total fees", &format!("{} XMR", crate::format::format_xmr(mp.stats.fee_total as u128)), None))
            (stat("Oldest", &if mp.stats.oldest > 0 { crate::format::format_age(mp.stats.oldest, crate::format::now_unix()) } else { "—".into() }, None))
        }
        @if mp.pages > 1 {
            @let pages = mp.pages;
            nav class="panel-head" aria-label="Mempool pages" {
                span class="small muted" { "Page " (mp.page + 1) " of " (pages) " · " (mp.matched_hashes) " matches · sorted across loaded transactions" }
                div class="actions" {
                    @if mp.page > 0 {
                        a class="btn btn-ghost" href=(pool_url(&mp.sort, &mp.order, live, mp.page-1)) { "← Previous" }
                    }
                    @if mp.page+1 < pages {
                        a class="btn btn-ghost" href=(pool_url(&mp.sort, &mp.order, live, mp.page+1)) { "Next →" }
                    }
                }
            }
        }
        @if let Some(w) = &mp.warning {
            p class="notice warn" { (w) }
        }
        section class="panel" {
            div class="panel-head" {
                h2 class="panel-title" { "Pending transactions" }
                form class="inline-filter" method="get" action="/mempool" {
                    (theme::field())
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
                                th class="num" aria-sort=[sort_state("fee")] { (sort_link("fee", "Fee (XMR)")) }
                                th class="num" aria-sort=[sort_state("fee_rate")] { (sort_link("fee_rate", "XMR/kB")) }
                                th class="num" aria-sort=[sort_state("size")] { (sort_link("size", "Size")) }
                                th class="num" { "Ring" }
                                th class="num" { "In / Out" }
                                @if mp.received_time_available { th class="num" aria-sort=[sort_state("time")] { (sort_link("time", "Seen")) } }
                            }
                        }
                        tbody {
                            @for tx in &mp.txs {
                                tr {
                                    td class="mono" {
                                        a href=(theme::link(format!("/tx/{}", tx.hash))) title=(tx.hash) { (short_hash(&tx.hash)) }
                                        @if tx.double_spend_seen { " " span class="tag warn" { "double spend" } }
                                    }
                                    td data-label="Fee (XMR)" class="num nowrap" { (tx.fee_xmr.as_deref().unwrap_or("—")) }
                                    td data-label="XMR/kB" class="num nowrap" { (tx.fee_per_kb_xmr.as_deref().unwrap_or("—")) }
                                    td data-label="Size" class="num nowrap" { (tx.size.map(crate::format::format_bytes).as_deref().unwrap_or("—")) }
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
