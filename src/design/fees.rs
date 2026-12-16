use super::{HtmlPage, Node, layout};
use crate::fees::{MAX_WEIGHT, quotes};
use crate::format::{commas, format_xmr};
use crate::rpc::FeeEstimate;
use crate::views::BlockView;
use maud::{Html, html};

pub fn page(fee: &FeeEstimate, weight: u64, node: Option<Node>, tools: bool) -> HtmlPage {
    let rows = quotes(fee, weight);
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Network fees" }
                h1 { "Fee calculator" }
                p class="lede" { "Compare current priority rates for the same transaction weight." }
            }
            a class="btn btn-ghost" href="" { "↻ Refresh rates" }
        }
        section class="panel" {
            form class="measure-form" method="get" action="/fees" {
                (super::theme::field())
                label for="weight" { "Transaction weight" }
                input id="weight" type="number" name="weight" min="1" max=(MAX_WEIGHT) required value=(weight);
                button type="submit" { "Calculate" }
            }
            p class="small muted" {
                "Use the weight shown on a transaction page. Size in bytes is a rough estimate for small transactions."
            }
            @if !rows.is_empty() {
                table class="records" {
                    thead {
                        tr {
                            th { "Priority" }
                            th class="num" { "Piconero / weight unit" }
                            th class="num" { "Fee (piconero)" }
                            th class="num" { "Fee (XMR)" }
                        }
                    }
                    tbody {
                        @for (priority,rate,total) in rows {
                            tr {
                                td { (priority) }
                                td class="num" data-label="Piconero / weight unit" { (commas(rate.into())) }
                                td class="num" data-label="Fee (piconero)" { (commas(total)) }
                                td class="num" data-label="Fee (XMR)" { strong { (format_xmr(total)) } }
                            }
                        }
                    }
                }
                p class="small muted" {
                    "Estimates use the node's current rates for weight " (commas(weight.into())) ". "
                    @if fee.quantization_mask > 1 {
                        "Fees round up to multiples of " (commas(fee.quantization_mask.into())) " piconero. "
                    }
                    "Priority does not guarantee a confirmation time."
                }
            } @else {
                p class="empty" { "The node has no fee estimates available." }
            }
        }
    };
    HtmlPage::ok(layout("Fee calculator", node, "fees", tools, content))
}

fn split_reward(block: &BlockView) -> Option<(u64, u64)> {
    if block.header.num_txes != block.txs.len() as u64 {
        return None;
    }
    let fees = block.txs.iter().try_fold(0u64, |sum, tx| {
        sum.checked_add(tx.fee_atomic.as_deref()?.parse().ok()?)
    })?;
    let reward = block.header.reward_atomic.parse::<u64>().ok()?;
    Some((reward.checked_sub(fees)?, fees))
}

pub fn reward_breakdown(block: &BlockView) -> Html {
    html! {
        section class="panel" {
            h2 class="panel-title" { "Block reward breakdown" }
            @if let Some((emission, fees)) = split_reward(block) {
                div class="reward-split mono" {
                    span { "Newly emitted " strong { (format_xmr(emission.into())) " XMR" } }
                    span { "+ Transaction fees " strong { (format_xmr(fees.into())) " XMR" } }
                    span { "= Miner reward " strong { (block.header.reward_xmr) " XMR" } }
                }
            } @else {
                p class="hint" { "A complete, consistent set of transaction fees is needed to separate fees from emission." }
            }
        }
    }
}
