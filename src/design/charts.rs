use super::{HtmlPage, Node, layout, nav_class, theme};
use crate::format::{
    commas, difficulty_value, format_bytes, format_duration, format_hashrate, format_utc,
    format_xmr,
};
use crate::rpc::BlockHeader;
use maud::{Html, html};
use std::fmt::Write;

use crate::stats::{RANGES, Window};

pub fn page(window: &Window, node: Node, tools_enabled: bool) -> HtmlPage {
    let headers = window.headers.as_slice();
    let range = window.range;
    let tip = crate::chain::top_height(&window.info);
    let target = if window.info.target == 0 {
        120
    } else {
        window.info.target
    };
    let end = headers.last().map_or(tip, |h| h.height);
    let history = if end < tip {
        format!("&end={end}")
    } else {
        String::new()
    };
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { (node.name) " · Block history" }
                h1 { "Network charts" }
            }
            nav class="nav" aria-label="Window size" {
                @for n in RANGES {
                    a class=(nav_class(range == n)) href=(theme::link(format!("/charts?blocks={n}{history}")))
                        aria-current=[(range == n).then_some("page")] { (n) " blocks" }
                }
            }
        }
        @if let Some(first) = headers.first() {
            div class="panel-head" {
                nav class="actions" aria-label="Block history" {
                    @if let Some(older) = first.height.checked_sub(1) {
                        a class="btn btn-ghost" href=(theme::link(format!("/charts?blocks={range}&end={older}"))) { "← Older" }
                    }
                    @if end < tip {
                        a class="btn btn-ghost" href=(theme::link(format!("/charts?blocks={range}&end={}", end.saturating_add(range).min(tip)))) { "Newer →" }
                        a class="btn btn-ghost" href=(theme::link(format!("/charts?blocks={range}"))) { "Latest" }
                    }
                }
                form class="measure-form" method="get" action="/charts" {
                    (theme::field())
                    input type="hidden" name="blocks" value=(range);
                    label for="end" { "End height" }
                    input type="number" id="end" name="end" min="0" max=(tip) value=(end) required;
                    button type="submit" { "Go" }
                }
            }
        }
        @if let [first, .., last] = headers {
            p class="muted small" {
                "Blocks " (commas(first.height.into())) " to " (commas(end.into())) " · "
                @if first.timestamp > 0 { (format_utc(first.timestamp)) } @else { "Unknown start time" }
                " to "
                @if last.timestamp > 0 { (format_utc(last.timestamp)) } @else { "Unknown end time" }
            }
            div class="panel-head small" {
                a href=(theme::link(format!("/stats?blocks={range}&end={end}"))) { "Network statistics →" }
                a href=(format!("/api/v1/blocks.csv?blocks={range}&end={end}")) { "Download CSV" }
            }
            (distribution(headers, block_target(last, target)))
            div class="charts" {
                (chart("Estimated hashrate", headers,
                    |h| difficulty_value(&h.wide_difficulty, h.difficulty) / u128::from(block_target(h, target)),
                    format_hashrate))
                (chart("Transactions per block", headers, |h| u128::from(h.num_txes) * 100, |v| {
                    if v.is_multiple_of(100) { commas(v / 100) } else { format!("{}.{:02}", commas(v / 100), v % 100) }
                }))
                (chart("Block size", headers, |h| h.block_size.into(), |v| format_bytes(v as u64)))
                (chart("Block reward", headers, |h| h.reward.into(), |v| format!("{} XMR", format_xmr(v))))
                (chart("Difficulty", headers, |h| difficulty_value(&h.wide_difficulty,h.difficulty), commas))
                (chart("Block weight", headers, |h| h.block_weight.into(), commas))
            }
            p class="muted small" {
                "Each point represents one block, oldest to newest. Hashrate is difficulty divided by the block time target. "
                "Transaction counts exclude the miner transaction. Rewards include fees."
            }
        } @else {
            p class="empty" { "Charts need at least two blocks. Choose a later end height or wait for the node to sync." }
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

fn block_target(header: &BlockHeader, target: u64) -> u64 {
    if header.major_version == 1 {
        60
    } else {
        target
    }
}

const BIN_SECONDS: u64 = 30;
const TAIL: usize = 20;

fn bin_label(i: usize) -> String {
    let start = i as u64 * BIN_SECONDS;
    if i == TAIL {
        format!("{start}s or more")
    } else {
        format!("{start}–{}s", start + BIN_SECONDS - 1)
    }
}

fn distribution(headers: &[BlockHeader], target: u64) -> Html {
    let mut bins = [0usize; TAIL + 1];
    let mut intervals = Vec::with_capacity(headers.len());
    let mut missing = 0;
    for pair in headers.windows(2) {
        if pair[0].timestamp == 0 || pair[1].timestamp == 0 {
            missing += 1;
        } else if let Some(seconds) = pair[1].timestamp.checked_sub(pair[0].timestamp) {
            let bin = (seconds / BIN_SECONDS).min(TAIL as u64) as usize;
            bins[bin] += 1;
            intervals.push(u128::from(seconds));
        }
    }
    let backwards = headers.len() - 1 - intervals.len() - missing;
    let step = bins.iter().max().unwrap().div_ceil(4);
    let target_x = target as f64 * 40.0 / BIN_SECONDS as f64;
    html! {
        section class="panel histogram" {
            div class="panel-head" {
                h2 class="panel-title" { "Block time distribution" }
                span class="mono muted" { (intervals.len()) " intervals · 30s bins" }
            }
            @if step > 0 {
                @let (median, mean) = summary(&intervals);
                div class="chart-labels" {
                    span { "Interval count" }
                    span class="target-key" { "Target " (target) "s" }
                }
                div class="histogram-plot" {
                    div class="count-axis" aria-hidden="true" {
                        @for tick in (0..=4).rev() {
                            span { (tick * step) }
                        }
                    }
                    svg viewBox="0 0 840 160" preserveAspectRatio="none" role="img" aria-label="Block intervals by frequency, in 30 second bins" {
                        path class="chart-grid" d="M0 4H840 M0 42H840 M0 80H840 M0 118H840 M0 156H840" {}
                        @for (i, &count) in bins.iter().enumerate() {
                            @let height = (38 * count).div_ceil(step);
                            rect x=(i * 40 + 3) y=(156 - height) width="34" height=(height) rx="2" {
                                title { (bin_label(i)) ": " (count) }
                            }
                        }
                        @if target_x <= 800.0 {
                            line class="target" x1=(target_x) x2=(target_x) y1="0" y2="158" vector-effect="non-scaling-stroke" {}
                        }
                    }
                    div class="time-axis" aria-hidden="true" {
                        @for label in ["0", "2m", "4m", "6m", "8m", "10m+"] { span { (label) } }
                    }
                }
                div class="chart-labels chart-summary" {
                    span { "Median " (format_duration(median as u64)) }
                    span { "Average " (format_duration(mean as u64)) }
                    span { "Longest " (format_duration(*intervals.iter().max().unwrap() as u64)) }
                }
                p class="small muted" {
                    "The target is a long-run average. Short waits are common and long gaps are possible. "
                    "Intervals use consecutive block timestamps. The last bar includes all waits of 10 minutes or more."
                }
                details class="small" {
                    summary { "Interval counts" }
                    table class="compact" {
                        thead { tr { th { "Seconds" } th class="num" { "Intervals" } th class="num" { "Share" } } }
                        tbody {
                            @for (i, count) in bins.iter().enumerate() {
                                tr {
                                    td { (bin_label(i)) }
                                    td class="num" { (count) }
                                    td class="num" { (format!("{:.1}%", *count as f64 * 100.0 / intervals.len() as f64)) }
                                }
                            }
                        }
                    }
                }
            }
            @if backwards > 0 {
                p class="small muted" { "Excluded intervals with backwards timestamps: " (backwards) "." }
            }
            @if missing > 0 {
                p class="small muted" { "Excluded intervals with missing timestamps: " (missing) "." }
            }
        }
    }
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
fn histogram_keeps_zero_and_long_intervals_but_excludes_negative_ones() {
    let headers = [0, 100, 100, 99, 129, 729, 1400].map(|timestamp| BlockHeader {
        timestamp,
        ..Default::default()
    });
    let html = distribution(&headers, 120).into_string();
    for label in [
        "0–29s: 1",
        "30–59s: 1",
        "600s or more: 2",
        "Median 5m 15s",
        "backwards timestamps: 1",
        "missing timestamps: 1",
    ] {
        assert!(html.contains(label), "{label}");
    }
}

#[test]
fn summaries_use_middle_values_and_round_without_overflow() {
    assert_eq!(summary(&[900, 200, 300, 100]), (250, 375));
    assert_eq!(summary(&[100, 800, 200]), (200, 367));
    assert_eq!(summary(&[u128::MAX; 3]), (u128::MAX, u128::MAX));
}

#[test]
fn line_chart_data_table_lists_every_point() {
    let headers = [
        BlockHeader {
            height: 10,
            num_txes: 2,
            ..Default::default()
        },
        BlockHeader {
            height: 11,
            num_txes: 5,
            ..Default::default()
        },
    ];
    let html = chart(
        "Transactions per block",
        &headers,
        |h| u128::from(h.num_txes) * 100,
        |v| commas(v / 100),
    )
    .into_string();
    assert!(html.contains("<summary>View data · 2 blocks</summary>"));
    assert!(html.contains("<th class=\"num\">Height</th>"));
    assert!(html.contains("<th class=\"num\">Transactions per block</th>"));
    assert!(html.contains("href=\"/block/10\">#10</a>"));
    assert!(html.contains("href=\"/block/11\">#11</a>"));
    assert!(html.contains("<td class=\"num mono\">2</td>"));
    assert!(html.contains("<td class=\"num mono\">5</td>"));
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
    let labels: Vec<_> = values.iter().map(|&v| label(v)).collect();
    let low = *values.iter().min().unwrap();
    let high = *values.iter().max().unwrap();
    let latest = &labels[labels.len() - 1];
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
                title { (title) " by height, " (&labels[0]) " to " (latest) }
                path class="chart-grid" d="M0 4H720 M0 42H720 M0 80H720 M0 118H720 M0 156H720" {}
                polygon points={"0,160 " (points) "720,160"} {}
                polyline points=(points) vector-effect="non-scaling-stroke" {}
            }
            div class="chart-labels" {
                @for block in [first, last] {
                    a href=(theme::link(format!("/block/{}", block.height))) { "#" (commas(block.height.into())) }
                }
            }
            div class="chart-labels chart-summary" {
                span { "Median " (label(median)) }
                span { "Average " (label(average)) }
            }
            details class="small chart-data" {
                summary { "View data · " (commas(values.len() as u128)) " blocks" }
                div class="table-wrap" {
                    table class="compact" {
                        thead {
                            tr {
                                th class="num" { "Height" }
                                th class="num" { (title) }
                            }
                        }
                        tbody {
                            @for (block, value) in headers.iter().zip(&labels) {
                                tr {
                                    td class="num mono" { a href=(theme::link(format!("/block/{}", block.height))) { "#" (commas(block.height.into())) } }
                                    td class="num mono" { (value) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
