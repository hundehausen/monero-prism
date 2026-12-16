use crate::crypto::TARGET_BLOCK_TIME_SECONDS;
use crate::format::{commas, format_duration, format_utc};
use crate::views::TxDetail;
use maud::{Html, html};

const TIMESTAMP_THRESHOLD: u64 = 500_000_000;

pub fn status(tx: &TxDetail, now: u64) -> (Html, bool) {
    let count = if tx.in_pool {
        Some(0)
    } else {
        tx.confirmations
    };
    let standard = if tx.coinbase { 60 } else { 10 };
    let lock = tx.unlock_time;
    let time_lock = lock >= TIMESTAMP_THRESHOLD;
    let height_lock = lock != 0 && !time_lock;
    let mined = tx.block_height.filter(|_| !tx.in_pool);
    let target = match (height_lock, mined) {
        (true, Some(h)) => standard.max(lock.saturating_sub(h)),
        _ => standard,
    };
    let known = (tx.coinbase || tx.version > 0) && (!height_lock || mined.is_some() || tx.in_pool);
    let remaining = count.filter(|_| known).map(|c| {
        let blocks = target.saturating_sub(c);
        let seconds = blocks.saturating_mul(TARGET_BLOCK_TIME_SECONDS);
        if time_lock {
            seconds.max(lock.saturating_sub(now))
        } else {
            seconds
        }
    });
    let pending = tx.in_pool || remaining.is_some_and(|s| s > 0);
    let status = html! {
        section class="confirmation" {
            @if tx.in_pool {
                strong class="tag warn" { "Pending · Mempool" }
            } @else if mined.is_some() || count.is_some_and(|c| c > 0) {
                strong class="tag ok" { "Confirmed" }
            } @else {
                strong class="tag" { "Status unknown" }
            }
            @if let Some(c) = count {
                strong { (commas(c.into())) (if c == 1 { " confirmation" } else { " confirmations" }) }
                @if known {
                    progress max=(target) value=(c.min(target)) aria-label="Confirmation progress" {}
                    span class="small muted" {
                        @if tx.coinbase { "Miner reward maturity" } @else { "Confirmation target" }
                        ": " (commas(target.into()))
                    }
                }
            }
            @if height_lock {
                span class="small muted" { "Unlock height #" (commas(lock.into())) }
            } @else if time_lock {
                span class="small muted" { "Time lock until " (format_utc(lock)) }
            }
            @if tx.in_pool {
                span class="small muted" { "Waiting for the first confirmation before estimating unlock." }
            } @else if let Some(seconds) = remaining {
                @if seconds > 0 {
                    strong class="small" { "Estimated unlock in ~" (format_duration(seconds)) }
                } @else {
                    span class="tag ok" { "Maturity reached" }
                }
            }
        }
    };
    (status, pending)
}

#[test]
fn maturity_accounts_for_height_and_time_locks() {
    let parsed =
        crate::crypto::parse_tx_hex(include_str!("../../tests/fixtures/pruned.hex")).unwrap();
    let mut tx = crate::crypto::build_tx_detail(&parsed, None, None, 109);
    tx.block_height = Some(100);
    tx.confirmations = Some(10);
    tx.unlock_time = 115;
    let now = 1_800_000_000;
    assert!(status(&tx, now).0.into_string().contains("~10m"));
    tx.unlock_time = now + 90;
    assert!(status(&tx, now).0.into_string().contains("~1m 30s"));
    assert!(!status(&tx, now + 90).1);
    tx.coinbase = true;
    tx.unlock_time = 160;
    tx.confirmations = Some(59);
    assert!(status(&tx, now).0.into_string().contains("~2m"));
    tx.confirmations = Some(60);
    assert!(!status(&tx, now).1);
}
