use crate::rpc::FeeEstimate;

pub const MAX_WEIGHT: u64 = 2_000_000;

pub fn weight(input: Option<&String>) -> Result<u64, &'static str> {
    match input.map_or(Ok(1500), |value| value.parse()) {
        Ok(n @ 1..=MAX_WEIGHT) => Ok(n),
        _ => Err("Enter a whole number between 1 and 2,000,000."),
    }
}

pub fn priority(i: usize) -> String {
    match i {
        0 => "Low".into(),
        1 => "Normal".into(),
        2 => "High".into(),
        3 => "Fastest".into(),
        _ => format!("Tier {}", i + 1),
    }
}

fn estimate(weight: u64, rate: u64, mask: u64) -> u128 {
    let quantum = u128::from(mask.max(1));
    (u128::from(weight) * u128::from(rate)).div_ceil(quantum) * quantum
}

pub fn quotes(fee: &FeeEstimate, weight: u64) -> Vec<(String, u64, u128)> {
    let tiers = &fee.fees[..fee.fees.len().min(8)];
    let base_only = tiers.iter().all(|&r| r == 0);
    let rates = if base_only {
        std::slice::from_ref(&fee.fee)
    } else {
        tiers
    };
    rates
        .iter()
        .enumerate()
        .filter(|(_, r)| **r > 0)
        .map(|(i, &rate)| {
            let label = if base_only {
                "Base".into()
            } else {
                priority(i)
            };
            (label, rate, estimate(weight, rate, fee.quantization_mask))
        })
        .collect()
}

#[test]
fn rounds_total_once_to_the_next_fee_multiple() {
    assert_eq!(estimate(1537, 20_000, 10_000), 30_740_000);
    assert_eq!(estimate(3, 7777, 10_000), 30_000);
    assert_eq!(estimate(3, 7777, 0), 23_331);
    assert!(estimate(MAX_WEIGHT, u64::MAX, 10_000) > u128::from(u64::MAX));
}
