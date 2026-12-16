use super::{HtmlPage, Node, layout, nav_class, panel, stat, theme};
use crate::format::{commas, difficulty_value, format_hashrate, format_xmr};
use crate::stats::{Emission, FeeSample, RANGES, Window};
use maud::{Html, html};

pub(super) fn window_nav(w: &Window, path: &str, history: &str) -> Html {
    html! {
        nav class="nav window-nav" aria-label="Block window" {
            @for n in RANGES {
                @let minutes = n * 2;
                a class=(nav_class(w.range == n)) href=(theme::link(format!("{path}?blocks={n}{history}")))
                    aria-current=[(w.range == n).then_some("page")] {
                    (n) " blocks"
                    small title="Estimated at two minutes per block" {
                        "≈ "
                        @if minutes < 60 { (minutes) " min" }
                        @else {
                            (minutes / 60) "h"
                            @if minutes % 60 != 0 { " " (minutes % 60) "m" }
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn elapsed(w: &Window) -> Html {
    html! {
        @if let Some(seconds) = w.elapsed() {
            " · "
            @if seconds >= 86400 {
                (seconds / 3600) "h " (seconds / 60 % 60) "m"
            } @else {
                (crate::format::format_duration(seconds))
            }
            " elapsed"
        }
    }
}

pub fn sparklines(blocks: &[crate::views::HeaderView]) -> Html {
    if blocks.len() < 2 {
        return html! {};
    }
    let series = [
        (
            "Transactions",
            blocks.iter().rev().map(|b| b.num_txes).collect::<Vec<_>>(),
        ),
        (
            "Weight",
            blocks.iter().rev().map(|b| b.block_weight).collect(),
        ),
    ];
    html! {
        a class="sparks" href=(theme::link("/charts?blocks=25")) {
            @for (name,values) in series {
                @let min = *values.iter().min().unwrap();
                @let max = *values.iter().max().unwrap();
                @let points = values.iter().enumerate().map(|(i,&v)| {
                    let y = if min == max {16} else {30 - (u128::from(v-min)*28 / u128::from(max-min))};
                    format!("{},{y}",i*120/(values.len()-1))
                }).collect::<Vec<_>>().join(" ");
                span { (name)
                    svg viewBox="0 0 120 32" role="img" {
                        title { (name) " over " (values.len()) " blocks: low " (min) ", high " (max) }
                        polyline points=(points) {}
                    }
                }
            }
        }
    }
}

fn summary(window: &Window) -> Html {
    let s = window.summary();
    let percent = |p: Option<f64>| p.map_or_else(|| "—".into(), |v| format!("{v:.2}%"));
    html! {
        div class="stat-grid" {
            (stat("Transactions",&s.transactions,Some("Excludes miner rewards")))
            (stat("Transactions / s",&s.transactions_per_second.map_or_else(||"—".into(),|v|format!("{v:.3}")),Some("Across measured intervals")))
            (stat("Empty blocks",&percent(s.empty_percent),Some(&format!("{} of {}",s.empty_blocks,s.blocks))))
            (stat("Difficulty change",&percent(s.difficulty_change_percent),Some("First to last block")))
        }
    }
}

fn fee_distribution(w: &Window, sample: Option<FeeSample>) -> Html {
    let Some(sample) = sample.filter(|s| s.bins.iter().any(|&v| v > 0)) else {
        return html! { p class="empty" { "No transaction fees available in this window." } };
    };
    let count = sample.bins.iter().sum::<usize>();
    let labels = [
        "< 0.00005",
        "0.00005 to < 0.0001",
        "0.0001 to < 0.0005",
        "0.0005 to < 0.001",
        "≥ 0.001",
    ];
    html! {
        p class="small muted" {
            (count) " of " (w.summary().transactions) " transaction fees sampled · "
            (w.headers.len()) " blocks · XMR"
        }
        @for (label,n) in labels.into_iter().zip(sample.bins) {
            div class="fee-bin" {
                span { (label) }
                progress max=(count) value=(n) aria-label=(label) {}
                span class="num" { (n) }
            }
        }
    }
}

pub fn page(
    w: &Window,
    emission: &Emission,
    fees: Option<FeeSample>,
    node: Node,
    tools: bool,
) -> HtmlPage {
    let end = w.headers.last().map_or(0, |h| h.height);
    let first = w.headers.first().map_or(0, |h| h.height);
    let limit = w.info.block_weight_limit;
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { (node.name) " · " (commas(first.into())) " to " (commas(end.into())) (elapsed(w)) }
                h1 { "Network statistics" }
            }
            (window_nav(w, "/stats", &format!("&end={end}")))
        }
        (summary(w))
        div class="panel-head small" {
            a href=(theme::link(format!("/charts?blocks={}&end={end}", w.range))) { "Explore charts →" }
            a href=(format!("/api/v1/blocks.csv?blocks={}&end={end}", w.range)) { "Download CSV" }
            a href=(theme::link("/stats")) { "Latest window" }
        }
        div class="charts" {
            (panel("Block weight",html! {
                @if let Some(h) = w.headers.last().filter(|_| limit > 0) {
                    p class="mono" { (commas(h.block_weight.into())) " / " (commas(limit.into())) " · " (format!("{:.1}%",h.block_weight as f64 * 100.0 / limit as f64)) }
                    progress class="capacity" max=(limit) value=(h.block_weight.min(limit)) aria-label="Weight against current limit" {}
                    p class="small muted" { "Last block compared with the current limit. Historical limits may differ." }
                } @else { p class="empty" { "No block weight limit available." } }
            }))
            (panel("Transaction fee distribution", fee_distribution(w, fees)))
            (panel("Tail emission today",html! {
                @if let Some(supply) = &emission.estimated_supply_xmr {
                    dl class="kv kv-wide" {
                        dt { "Estimated supply" } dd class="mono" { "≈ " (super::commas_str(supply)) " XMR" }
                        dt { "Base subsidy" } dd { "0.6 XMR per block" }
                        dt { "Daily target" } dd { "432 XMR" }
                    }
                    p class="small muted" { "Estimated issuance at the tip from the mainnet tail threshold and blocks since #2,641,623. This ignores reward penalties and cannot account for lost coins." }
                } @else { p class="empty" { "Supply estimates are available on mainnet after tail emission starts." } }
            }))
            (panel("Miner rewards", html! {
                dl class="kv kv-wide" {
                    dt { "Selected window" } dd class="mono" { (w.summary().rewards_xmr) " XMR including fees" }
                    @if let (Some(coins),Some(fees)) = (&emission.recent_emission_xmr,&emission.recent_fees_xmr) {
                        dt { "Latest " (emission.recent_blocks) " blocks" }
                        dd class="mono" { (coins) " XMR minted + " (fees) " XMR fees" }
                    }
                }
                p { a href=(theme::link("/mining")) { "Mining calculator →" } }
            }))
        }
    };
    HtmlPage::ok(layout(
        "Network statistics",
        Some(node),
        "stats",
        tools,
        content,
    ))
}

pub fn mining(w: &Window, rate: u64, node: Node, tools: bool) -> HtmlPage {
    let difficulty = difficulty_value(&w.info.wide_difficulty, w.info.difficulty);
    let target = if w.info.target > 0 {
        w.info.target
    } else {
        120
    };
    let revenue = w.headers.iter().map(|h| u128::from(h.reward)).sum::<u128>();
    let content = html! {
        div class="page-head" {
            h1 { "Mining calculator" }
            a href=(theme::link("/stats")) { "← Network statistics" }
        }
        section class="panel" {
            form class="measure-form" method="get" action="/mining" {
                (theme::field())
                label for="hashrate" { "Your hashrate (H/s)" }
                input type="number" id="hashrate" name="hashrate" value=(rate) min="1" max="1000000000000" required;
                button type="submit" { "Calculate" }
            }
            @if difficulty > 0 && !w.headers.is_empty() {
                @let average = revenue / w.headers.len() as u128;
                @let daily = 86400.0 * rate as f64 / difficulty as f64;
                p class="small muted" {
                    (format_hashrate(rate.into())) " at current difficulty " (commas(difficulty)) " · Network estimate "
                    (format_hashrate(difficulty / u128::from(target))) " · Mean reward over " (w.headers.len()) " blocks: " (format_xmr(average)) " XMR."
                }
                div class="stat-grid" {
                    @for days in [1,30,365] {
                        (stat(&format!("{days} day{}", if days==1 {""} else {"s"}), &format!("{:.8}",daily * f64::from(days) * average as f64 / 1e12),Some("Expected XMR")))
                    }
                    (stat("Solo block interval", &format!("{:.2}",1.0 / daily),Some("Expected days")))
                }
                p class="small muted" { "Averages assume steady difficulty and hashrate. Rewards vary and exclude pool fees and electricity costs." }
            } @else { p class="empty" { "Waiting for difficulty and block rewards." } }
        }
    };
    HtmlPage::ok(layout(
        "Mining calculator",
        Some(node),
        "stats",
        tools,
        content,
    ))
}
