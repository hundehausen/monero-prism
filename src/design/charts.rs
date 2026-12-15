use super::{HtmlPage, Node, layout, nav_class};
use crate::format::{
    commas, difficulty_value, format_bytes, format_hashrate, format_utc, format_xmr,
};
use crate::rpc::BlockHeader;
use maud::{Html, html};
use std::fmt::Write;

pub const RANGES: [u64; 3] = [25, 100, 720];

pub fn page(
    headers: &[BlockHeader],
    range: u64,
    target: u64,
    node: Node,
    tools_enabled: bool,
) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { (node.name) " · Block history" }
                h1 { "Network charts" }
            }
            nav class="nav" aria-label="Recent blocks" {
                @for n in RANGES {
                    a class=(nav_class(range == n)) href=(format!("/charts?blocks={n}"))
                        aria-current=[(range == n).then_some("page")] { (n) " blocks" }
                }
            }
        }
        @if let [first, .., last] = headers {
            p class="muted small" {
                (headers.len()) " blocks · " (format_utc(first.timestamp)) " to " (format_utc(last.timestamp))
            }
            div class="charts" {
                (chart("Estimated hashrate", headers,
                    |h| difficulty_value(&h.wide_difficulty, h.difficulty) / u128::from(target),
                    format_hashrate))
                (chart("Transactions per block", headers, |h| u128::from(h.num_txes) * 100, |v| {
                    if v.is_multiple_of(100) { commas(v / 100) } else { format!("{}.{:02}", commas(v / 100), v % 100) }
                }))
                (chart("Block size", headers, |h| h.block_size.into(), |v| format_bytes(v as u64)))
                (chart("Block reward", headers, |h| h.reward.into(), |v| format!("{} XMR", format_xmr(v))))
            }
            p class="muted small" {
                "Each point represents one block, oldest to newest. Hashrate is difficulty divided by the "
                (target) "s target. Transaction counts exclude the miner transaction. Rewards include fees."
            }
        } @else {
            p class="empty" { "Charts need at least two blocks. Check back as the node syncs." }
        }
    };
    HtmlPage::ok(layout(
        "Network charts",
        Some(node),
        "charts",
        tools_enabled,
        content,
    ))
}

fn summary(values: &[u128]) -> (u128, u128) {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    let left = sorted[(sorted.len() - 1) / 2];
    let right = sorted[mid];
    let median = left + (right - left).div_ceil(2);
    let count = values.len() as u128;
    // Divide before summing so even wide difficulty values cannot overflow.
    let average = values.iter().map(|v| v / count).sum::<u128>()
        + (values.iter().map(|v| v % count).sum::<u128>() + count / 2) / count;
    (median, average)
}

#[test]
fn summaries_use_middle_values_and_round_without_overflow() {
    assert_eq!(summary(&[900, 200, 300, 100]), (250, 375));
    assert_eq!(summary(&[100, 800, 200]), (200, 367));
    assert_eq!(summary(&[u128::MAX; 3]), (u128::MAX, u128::MAX));
}

fn chart(
    title: &str,
    headers: &[BlockHeader],
    value: impl Fn(&BlockHeader) -> u128,
    label: fn(u128) -> String,
) -> Html {
    let first = &headers[0];
    let last = &headers[headers.len() - 1];
    let values: Vec<_> = headers.iter().map(value).collect();
    let low = *values.iter().min().unwrap();
    let high = *values.iter().max().unwrap();
    let latest = label(values[values.len() - 1]);
    let (median, average) = summary(&values);
    let mut points = String::new();
    for (i, &v) in values.iter().enumerate() {
        let x = i as f64 * 720.0 / (values.len() - 1) as f64;
        let y = if high == low {
            80.0
        } else {
            156.0 - 152.0 * (v - low) as f64 / (high - low) as f64
        };
        write!(points, "{x:.1},{y:.1} ").unwrap();
    }
    html! {
        section class="panel" {
            div class="panel-head" {
                h2 class="panel-title" { (title) }
                strong class="mono" { (latest) }
            }
            div class="chart-labels" {
                span { "Low " (label(low)) }
                span { "High " (label(high)) }
            }
            svg viewBox="0 0 720 160" preserveAspectRatio="none" role="img" {
                title { (title) " by height, " (label(values[0])) " to " (latest) }
                path class="chart-grid" d="M0 4H720 M0 42H720 M0 80H720 M0 118H720 M0 156H720" {}
                polygon points={"0,160 " (points) "720,160"} {}
                polyline points=(points) vector-effect="non-scaling-stroke" {}
            }
            div class="chart-labels" {
                @for block in [first, last] {
                    a href=(format!("/block/{}", block.height)) { "#" (commas(block.height.into())) }
                }
            }
            div class="chart-labels chart-summary" {
                span { "Median " (label(median)) }
                span { "Average " (label(average)) }
            }
        }
    }
}
