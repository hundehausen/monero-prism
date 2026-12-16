use crate::crypto::TARGET_BLOCK_TIME_SECONDS;
use crate::format::{commas, format_duration};
use crate::views::{RingMemberView, TxInputView};
use maud::{Html, html};
use std::collections::{HashMap, HashSet};

pub fn shared_members(inputs: &[TxInputView]) -> HashSet<(&str, u64)> {
    let mut seen = HashMap::new();
    let mut shared = HashSet::new();
    for (i, input) in inputs.iter().enumerate() {
        for member in &input.ring_members {
            let id = (input.amount_atomic.as_str(), member.index);
            if seen.insert(id, i).is_some_and(|previous| previous != i) {
                shared.insert(id);
            }
        }
    }
    shared
}

pub fn age(member: &RingMemberView, mined: Option<u64>) -> Option<u64> {
    let blocks = match mined {
        Some(h) => h.checked_sub(member.height?)?,
        None => member.age_blocks?,
    };
    Some(blocks.saturating_mul(TARGET_BLOCK_TIME_SECONDS))
}

const DAY: u64 = 86_400;
const BOUNDS: [u64; 5] = [3600, DAY, 7 * DAY, 28 * DAY, 365 * DAY];
const LABELS: [&str; 6] = [
    "< 1h",
    "1h to 1d",
    "1 to 7d",
    "7 to 28d",
    "28 to 365d",
    "≥ 365d",
];

pub fn visualization(members: &[RingMemberView], mined: Option<u64>) -> Html {
    let mut ages = Vec::new();
    let mut bins = [0usize; LABELS.len()];
    let mut heights = Vec::new();
    for m in members {
        if let Some(h) = m.height {
            heights.push(h);
        }
        if let Some(seconds) = age(m, mined) {
            ages.push(seconds);
            bins[BOUNDS.partition_point(|&b| b <= seconds)] += 1;
        }
    }
    ages.sort_unstable();
    heights.sort_unstable();
    let (Some(&young), Some(&old)) = (ages.first(), ages.last()) else {
        return html! { p class="small muted" { "No ring ages available." } };
    };
    let mid = ages.len() / 2;
    let median = ages[(ages.len() - 1) / 2].midpoint(ages[mid]);
    html! {
        div class="ring-viz" {
            div {
                h3 { "Ring member ages " (if mined.is_some() { "at inclusion" } else { "now" }) }
                p class="small muted" { "Estimated at 2 minutes per block · " (ages.len()) " of " (members.len()) " members" }
                @for (label, count) in LABELS.iter().zip(bins) {
                    div class="age-bin" {
                        span { (label) }
                        svg viewBox="0 0 300 8" preserveAspectRatio="none" aria-hidden="true" {
                            rect width=(300 * count / ages.len()) height="8" rx="2" {}
                        }
                        span class="num" { (count) }
                    }
                }
            }
            div {
                div class="chart-labels" {
                    @for (label, value) in [("Youngest", young), ("Median", median), ("Oldest", old)] {
                        span { (label) br; strong { (format_duration(value)) } }
                    }
                }
                @if let (Some(&first), Some(&last)) = (heights.first(), heights.last()) {
                    h3 { "Output creation heights" }
                    svg class="ring-timeline" viewBox="0 0 500 32" preserveAspectRatio="none" role="img" aria-label="Ring members by creation block, oldest to newest" {
                        path class="chart-grid" d="M0 16H500" {}
                        @for h in heights {
                            @let x = if first == last { 250 } else { 2 + u128::from(h - first) * 496 / u128::from(last - first) };
                            rect x=(x - 2) width="4" y="4" height="24" rx="2" {
                                title { "Block " (h) }
                            }
                        }
                    }
                    div class="chart-labels" {
                        @for h in [first, last] {
                            a href=(super::theme::link(format!("/block/{h}"))) { "#" (commas(h.into())) }
                        }
                    }
                }
            }
        }
    }
}
