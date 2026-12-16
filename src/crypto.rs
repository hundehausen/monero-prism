use crate::format::{clean_hex, format_duration, format_xmr};
use crate::rpc::{OutInfo, TxRpc};
use crate::views::{
    DecodeResult, DecodedOutput, ExtraFieldView, ProveOutput, ProveResult, RingMemberView,
    TxDetail, TxInputView, TxOutputView, TxSummary,
};
use curve25519_dalek::constants::ED25519_BASEPOINT_POINT;
use curve25519_dalek::edwards::CompressedEdwardsY;
use curve25519_dalek::scalar::Scalar;
use monero::blockdata::transaction::{
    SubField, Transaction, TransactionPrefix, TxIn, TxOut, TxOutTarget,
};
use monero::consensus::encode::{deserialize, deserialize_partial};
use monero::cryptonote::hash::{Hash, Hashable as _};
use monero::cryptonote::onetime_key::KeyGenerator;
use monero::util::address::AddressType;
use monero::util::ringct::{EcdhInfo, RctSigBase, RctType};
use monero::{Address, Network, PrivateKey, PublicKey, ViewPair};
use std::collections::HashMap;
use std::str::FromStr;
use zeroize::{Zeroize, Zeroizing};

pub const MAX_INPUTS: usize = 4096;
pub const MAX_OUTPUTS: usize = 8192;
pub const TARGET_BLOCK_TIME_SECONDS: u64 = 120;

#[derive(Clone)]
pub struct ParsedTx {
    pub tx: Transaction,
    pub size: u64,
    pub partial: bool,
}

impl ParsedTx {
    pub fn prefix(&self) -> &TransactionPrefix {
        &self.tx.prefix
    }

    pub fn hash_hex(&self) -> Option<String> {
        (!self.partial).then(|| hex::encode(self.tx.hash().to_bytes()))
    }

    fn weight(&self) -> Option<u64> {
        if self.partial {
            return None;
        }
        let fields = match self.tx.rct_signatures.sig.as_ref().map(|s| s.rct_type) {
            Some(RctType::BulletproofPlus) => 6,
            Some(RctType::Bulletproof | RctType::Bulletproof2 | RctType::Clsag) => 9,
            _ => return Some(self.size),
        };
        let padded = (self.prefix().outputs.len() as u64).next_power_of_two();
        if padded <= 2 {
            return Some(self.size);
        }
        if padded > 16 {
            return None;
        }
        let base = 16 * (fields + 14);
        let proof = 32 * (fields + 2 * (6 + u64::from(padded.ilog2())));
        Some(self.size + (base * padded - proof) * 4 / 5)
    }
}

pub fn parse_tx_hex(raw: &str) -> Result<ParsedTx, String> {
    let clean = clean_hex(raw)?;
    let bytes = hex::decode(&clean).map_err(|_| "invalid hex input".to_string())?;
    if bytes.is_empty() {
        return Err("empty transaction data".into());
    }
    match deserialize::<Transaction>(&bytes) {
        Ok(tx) => Ok(ParsedTx {
            tx,
            size: bytes.len() as u64,
            partial: false,
        }),
        Err(_) => {
            let (prefix, consumed) = deserialize_partial::<TransactionPrefix>(&bytes)
                .map_err(|_| "could not decode transaction prefix")?;
            let mut rest = &bytes[consumed..];
            let mut tx = Transaction {
                prefix,
                ..Default::default()
            };
            if tx.prefix.version.0 == 2 && !rest.is_empty() {
                tx.rct_signatures.sig = RctSigBase::consensus_decode(
                    &mut rest,
                    tx.prefix.inputs.len(),
                    tx.prefix.outputs.len(),
                )
                .map_err(|_| "could not decode RingCT base")?;
            }
            if !rest.is_empty() {
                return Err("unexpected trailing transaction data".into());
            }
            Ok(ParsedTx {
                tx,
                size: bytes.len() as u64,
                partial: true,
            })
        }
    }
}

fn rpc_hex(rpc: &TxRpc) -> Result<&str, String> {
    if !rpc.as_hex.trim().is_empty() {
        Ok(&rpc.as_hex)
    } else if !rpc.pruned_as_hex.trim().is_empty() {
        Ok(&rpc.pruned_as_hex)
    } else {
        Err("raw transaction data is not available on this node".into())
    }
}

pub fn parse_tx_rpc(rpc: &TxRpc) -> Result<ParsedTx, String> {
    parse_tx_hex(rpc_hex(rpc)?)
}

pub fn verified_tx(rpc: &TxRpc, expected: &str) -> Result<ParsedTx, String> {
    let parsed = parse_tx_rpc(rpc)?;
    let hash = match parsed.hash_hex() {
        Some(hash) => hash,
        None => {
            // A pruned v2 transaction still commits to the omitted proof by hash.
            if parsed.prefix().version.0 != 2
                || parsed.tx.rct_signatures.sig.is_none()
                || !crate::format::valid_hash(&rpc.prunable_hash)
            {
                return Err("Not enough data to verify the transaction ID".into());
            }
            let bytes =
                hex::decode(clean_hex(rpc_hex(rpc)?)?).map_err(|_| "Invalid pruned transaction")?;
            let (_, split) = deserialize_partial::<TransactionPrefix>(&bytes)
                .map_err(|_| "Invalid transaction prefix")?;
            let mut hashes = Vec::with_capacity(96);
            hashes.extend(Hash::new(&bytes[..split]).to_bytes());
            hashes.extend(Hash::new(&bytes[split..]).to_bytes());
            hashes.extend(hex::decode(&rpc.prunable_hash).map_err(|_| "Invalid prunable hash")?);
            hex::encode(Hash::new(&hashes).to_bytes())
        }
    };
    if !hash.eq_ignore_ascii_case(expected) {
        return Err("Transaction data does not match the requested ID".into());
    }
    Ok(parsed)
}

/// Return the full serialized transaction hex when the node provides it.
/// Some daemons put coinbase transactions (which have no prunable part) in
/// `pruned_as_hex` with an empty `as_hex`; treat those as complete only when
/// they decode as a full transaction.
pub fn raw_tx_hex(rpc: &TxRpc) -> Option<String> {
    if !rpc.as_hex.trim().is_empty() {
        return Some(rpc.as_hex.trim().to_ascii_lowercase());
    }
    if !rpc.pruned_as_hex.trim().is_empty()
        && let Ok(parsed) = parse_tx_rpc(rpc)
        && !parsed.partial
    {
        return Some(rpc.pruned_as_hex.trim().to_ascii_lowercase());
    }
    None
}

pub fn is_coinbase(prefix: &TransactionPrefix) -> bool {
    prefix
        .inputs
        .iter()
        .any(|input| matches!(input, TxIn::Gen { .. }))
}

fn rct_code(rct_type: RctType) -> u8 {
    match rct_type {
        RctType::Null => 0,
        RctType::Full => 1,
        RctType::Simple => 2,
        RctType::Bulletproof => 3,
        RctType::Bulletproof2 => 4,
        RctType::Clsag => 5,
        RctType::BulletproofPlus => 6,
    }
}

fn plain_amounts(prefix: &TransactionPrefix, sig: Option<&RctSigBase>) -> bool {
    if is_coinbase(prefix) || prefix.version.0 == 1 {
        return true;
    }
    matches!(sig.map(|s| s.rct_type), Some(RctType::Null))
}

pub fn output_key_hex(out: &TxOut) -> String {
    match &out.target {
        TxOutTarget::ToKey { key } => hex::encode(key),
        TxOutTarget::ToTaggedKey { key, .. } => hex::encode(key),
    }
}

pub fn output_view_tag(out: &TxOut) -> Option<u8> {
    match &out.target {
        TxOutTarget::ToTaggedKey { view_tag, .. } => Some(*view_tag),
        TxOutTarget::ToKey { .. } => None,
    }
}

pub fn key_offsets_to_indices(offsets: &[monero::VarInt]) -> Result<Vec<u64>, String> {
    let mut acc: u64 = 0;
    let mut indices = Vec::with_capacity(offsets.len());
    for off in offsets {
        acc = acc
            .checked_add(off.0)
            .ok_or_else(|| "ring member index overflow".to_string())?;
        indices.push(acc);
    }
    Ok(indices)
}

pub fn ring_size(prefix: &TransactionPrefix) -> u32 {
    prefix
        .inputs
        .iter()
        .find_map(|input| match input {
            TxIn::ToKey { key_offsets, .. } => Some(key_offsets.len() as u32),
            TxIn::Gen { .. } => None,
        })
        .unwrap_or(0)
}

pub fn tx_fee_pico(tx: &Transaction) -> Option<u64> {
    if is_coinbase(&tx.prefix) {
        return Some(0);
    }
    if tx.prefix.version.0 == 1 {
        let inputs = tx
            .prefix
            .inputs
            .iter()
            .try_fold(0u64, |sum, input| match input {
                TxIn::ToKey { amount, .. } => sum.checked_add(amount.0),
                _ => None,
            })?;
        return tx
            .prefix
            .outputs
            .iter()
            .try_fold(inputs, |sum, out| sum.checked_sub(out.amount.0));
    }
    tx.rct_signatures.sig.as_ref().map(|s| s.txn_fee.as_pico())
}

pub fn build_tx_detail(
    parsed: &ParsedTx,
    rpc: Option<&TxRpc>,
    outs: Option<&HashMap<crate::rpc::OutputId, OutInfo>>,
    tip_height: u64,
) -> TxDetail {
    let prefix = parsed.prefix();
    let sig = parsed.tx.rct_signatures.sig.as_ref();
    let coinbase = is_coinbase(prefix);
    let plain = plain_amounts(prefix, sig);
    let rct_type = sig.map(|s| s.rct_type.to_string());
    let rct_type_code = sig.map(|s| rct_code(s.rct_type));

    let hash = rpc
        .map(|r| r.tx_hash.to_ascii_lowercase())
        .filter(|h| !h.is_empty())
        .or_else(|| parsed.hash_hex())
        .unwrap_or_default();

    let mut extra_fields: Vec<ExtraFieldView> = vec![];
    let mut tx_pubkey: Option<String> = None;
    let mut additional_pubkeys: Vec<String> = vec![];
    let mut payment_id: Option<String> = None;
    let mut encrypted_payment_id: Option<String> = None;

    let extra = prefix.extra.try_parse();
    for field in &extra.0 {
        match field {
            SubField::TxPublicKey(pk) => {
                let v = hex::encode(pk.as_bytes());
                tx_pubkey = Some(v.clone());
                extra_fields.push(ExtraFieldView {
                    kind: "Tx public key".into(),
                    value: v,
                });
            }
            SubField::AdditionalPublickKey(keys) => {
                for key in keys {
                    let v = hex::encode(key.as_bytes());
                    additional_pubkeys.push(v.clone());
                    extra_fields.push(ExtraFieldView {
                        kind: "Additional public key".into(),
                        value: v,
                    });
                }
            }
            SubField::Nonce(bytes) => {
                let v = hex::encode(bytes);
                if bytes.len() == 33 && bytes[0] == 0x00 {
                    payment_id = Some(hex::encode(&bytes[1..]));
                } else if bytes.len() == 9 && bytes[0] == 0x01 {
                    encrypted_payment_id = Some(hex::encode(&bytes[1..]));
                }
                extra_fields.push(ExtraFieldView {
                    kind: "Nonce".into(),
                    value: v,
                });
            }
            SubField::Padding(n) => extra_fields.push(ExtraFieldView {
                kind: "Padding".into(),
                value: format!("{n} zero bytes"),
            }),
            SubField::MergeMining(depth, hash) => extra_fields.push(ExtraFieldView {
                kind: "Merge mining".into(),
                value: format!("depth {} · {}", depth.0, hex::encode(hash.to_bytes())),
            }),
            SubField::MysteriousMinerGate(bytes) => extra_fields.push(ExtraFieldView {
                kind: "MinerGate".into(),
                value: hex::encode(bytes),
            }),
        }
    }

    let mut inputs: Vec<TxInputView> = Vec::with_capacity(prefix.inputs.len().min(MAX_INPUTS));
    for input in prefix.inputs.iter().take(MAX_INPUTS) {
        match input {
            TxIn::Gen { height } => inputs.push(TxInputView {
                coinbase: true,
                height: Some(height.0),
                amount_atomic: "0".into(),
                key_image: None,
                key_offsets: vec![],
                ring_indices: vec![],
                ring_members: vec![],
            }),
            TxIn::ToKey {
                amount,
                key_offsets,
                k_image,
            } => {
                let offsets: Vec<u64> = key_offsets.iter().map(|v| v.0).collect();
                let ring_indices = key_offsets_to_indices(key_offsets).unwrap_or_default();
                let mut ring_members = Vec::with_capacity(ring_indices.len());
                if let Some(map) = outs {
                    for idx in &ring_indices {
                        if let Some(info) = map.get(&(amount.0, *idx)) {
                            let age_blocks = tip_height.checked_sub(info.height);
                            ring_members.push(RingMemberView {
                                index: *idx,
                                height: Some(info.height),
                                age_blocks,
                                age_time: age_blocks.map(|blocks| {
                                    format_duration(
                                        blocks.saturating_mul(TARGET_BLOCK_TIME_SECONDS),
                                    )
                                }),
                                txid: Some(info.txid.to_ascii_lowercase()),
                                key: Some(info.key.clone()),
                                unlocked: Some(info.unlocked),
                            });
                        } else {
                            ring_members.push(RingMemberView {
                                index: *idx,
                                height: None,
                                age_blocks: None,
                                age_time: None,
                                txid: None,
                                key: None,
                                unlocked: None,
                            });
                        }
                    }
                }
                inputs.push(TxInputView {
                    coinbase: false,
                    height: None,
                    amount_atomic: amount.0.to_string(),
                    key_image: Some(hex::encode(k_image.image.to_bytes())),
                    key_offsets: offsets,
                    ring_indices,
                    ring_members,
                });
            }
        }
    }

    let mut outputs: Vec<TxOutputView> = Vec::with_capacity(prefix.outputs.len().min(MAX_OUTPUTS));
    for (idx, out) in prefix.outputs.iter().enumerate().take(MAX_OUTPUTS) {
        let public_key = output_key_hex(out);
        let (amount_atomic, amount_xmr, amount_known) = if plain {
            let a = out.amount.0;
            (Some(a.to_string()), Some(format_xmr(a as u128)), true)
        } else {
            (None, None, false)
        };
        outputs.push(TxOutputView {
            index: idx as u32,
            amount_atomic,
            amount_xmr,
            amount_known,
            public_key,
            view_tag: output_view_tag(out),
        });
    }

    let fee_pico = tx_fee_pico(&parsed.tx);
    let block_timestamp = rpc.and_then(|r| r.block_timestamp);
    let raw_available = rpc
        .map(|r| !r.as_hex.trim().is_empty())
        .unwrap_or(!parsed.partial);

    TxDetail {
        hash,
        block_height: rpc.and_then(|r| r.block_height),
        block_timestamp,
        timestamp_utc: block_timestamp.map(crate::format::format_utc),
        confirmations: rpc.and_then(|r| r.confirmations),
        in_pool: rpc.and_then(|r| r.in_pool).unwrap_or(false),
        double_spend_seen: rpc.and_then(|r| r.double_spend_seen).unwrap_or(false),
        size: parsed.size,
        weight: parsed.weight(),
        fee_atomic: fee_pico.map(|f| f.to_string()),
        fee_xmr: fee_pico.map(|f| format_xmr(f as u128)),
        version: prefix.version.0,
        unlock_time: prefix.unlock_time.0,
        rct_type,
        rct_type_code,
        coinbase,
        inputs,
        outputs,
        extra_hex: hex::encode(&prefix.extra.0),
        extra_fields,
        tx_pubkey,
        additional_pubkeys,
        payment_id,
        encrypted_payment_id,
        pruned_partial: parsed.partial,
        raw_available,
        raw_hex: None,
        ring_lookup_available: outs.is_some(),
        ring_lookup_note: if outs.is_none() && !coinbase {
            Some("Ring member lookup was not performed.".into())
        } else {
            None
        },
    }
}

pub fn tx_summary_from_rpc(rpc: &TxRpc) -> TxSummary {
    let hash = rpc.tx_hash.to_ascii_lowercase();
    match parse_tx_rpc(rpc) {
        Ok(parsed) => {
            let prefix = parsed.prefix();
            let sig = parsed.tx.rct_signatures.sig.as_ref();
            let coinbase = is_coinbase(prefix);
            let fee_pico = tx_fee_pico(&parsed.tx);
            TxSummary {
                hash,
                size: parsed.size,
                fee_atomic: fee_pico.map(|f| f.to_string()),
                fee_xmr: fee_pico.map(|f| format_xmr(f as u128)),
                inputs: Some(prefix.inputs.len() as u32),
                outputs: Some(prefix.outputs.len() as u32),
                ring_size: Some(ring_size(prefix)),
                coinbase,
                version: prefix.version.0,
                confirmations: rpc.confirmations,
                block_height: rpc.block_height,
                timestamp: rpc.block_timestamp.or(rpc.received_timestamp),
                in_pool: rpc.in_pool.unwrap_or(false),
                double_spend_seen: rpc.double_spend_seen.unwrap_or(false),
                rct_type: sig.map(|s| s.rct_type.to_string()),
            }
        }
        Err(_) => TxSummary {
            hash,
            size: rpc.available_bytes(),
            fee_atomic: None,
            fee_xmr: None,
            inputs: None,
            outputs: None,
            ring_size: None,
            coinbase: false,
            version: 0,
            confirmations: rpc.confirmations,
            block_height: rpc.block_height,
            timestamp: rpc.block_timestamp.or(rpc.received_timestamp),
            in_pool: rpc.in_pool.unwrap_or(false),
            double_spend_seen: rpc.double_spend_seen.unwrap_or(false),
            rct_type: None,
        },
    }
}

pub fn network_label(network: Network) -> &'static str {
    match network {
        Network::Mainnet => "mainnet",
        Network::Testnet => "testnet",
        Network::Stagenet => "stagenet",
    }
}

pub fn address_type_label(addr_type: AddressType) -> &'static str {
    match addr_type {
        AddressType::Standard => "standard",
        AddressType::Integrated(_) => "integrated",
        AddressType::SubAddress => "subaddress",
    }
}

pub fn parse_address(input: &str) -> Result<Address, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter a Monero address.".into());
    }
    Address::from_str(trimmed).map_err(|error| {
        use monero::util::address::Error as AddressError;
        match error {
            AddressError::InvalidChecksum => {
                "That address checksum is invalid. Check for typos or a missing character.".into()
            }
            AddressError::InvalidMagicByte => {
                "That address prefix is not a valid Monero standard, subaddress, or integrated address.".into()
            }
            AddressError::InvalidPaymentId => {
                "That integrated address has an invalid payment ID.".into()
            }
            AddressError::InvalidFormat => {
                "That address is invalid: its public keys could not be decoded.".into()
            }
            AddressError::Encoding(_) => {
                "That address is too short or too long. Paste the complete address.".into()
            }
            AddressError::Base58(_) => {
                "That address contains an invalid character or has an invalid length.".into()
            }
            _ => "That address is not valid.".into(),
        }
    })
}

fn secret_bytes(input: &str, label: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let mut clean = Zeroizing::new(String::with_capacity(input.len()));
    clean.extend(input.chars().filter(|c| !c.is_whitespace()));
    let hex = clean
        .strip_prefix("0x")
        .or_else(|| clean.strip_prefix("0X"))
        .unwrap_or(&clean);
    if hex.is_empty() {
        return Err(format!("Enter the {label}."));
    }
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "The {label} can only contain hexadecimal characters (0–9, a–f)."
        ));
    }
    if !hex.len().is_multiple_of(2) {
        return Err(format!(
            "The {label} must have an even number of hexadecimal characters (you entered {}).",
            hex.chars().count()
        ));
    }
    let mut bytes = Zeroizing::new(vec![0; hex.len() / 2]);
    hex::decode_to_slice(hex, &mut bytes)
        .map_err(|_| format!("The {label} is not valid hexadecimal."))?;
    Ok(bytes)
}

pub struct SecretKey(pub PrivateKey);

impl Drop for SecretKey {
    fn drop(&mut self) {
        self.0.scalar.zeroize();
    }
}

struct SecretPair(ViewPair);

impl Drop for SecretPair {
    fn drop(&mut self) {
        self.0.view.scalar.zeroize();
    }
}

struct Derivation(KeyGenerator);

impl Drop for Derivation {
    fn drop(&mut self) {
        self.0.rv.point.0.zeroize();
    }
}

pub fn parse_private_key(input: &str) -> Result<SecretKey, String> {
    let bytes = secret_bytes(input, "private view key")?;
    if bytes.len() != 32 {
        return Err(format!(
            "The private view key must be 64 hexadecimal characters (you entered {}).",
            bytes.len() * 2
        ));
    }
    PrivateKey::from_slice(&bytes)
        .map(SecretKey)
        .map_err(|_| "The private view key is not a valid Monero private key.".to_string())
}

fn parse_tx_keys(input: &str) -> Result<Vec<SecretKey>, String> {
    let bytes = secret_bytes(input, "transaction key")?;
    if !bytes.len().is_multiple_of(32) {
        return Err(format!(
            "A transaction key must be 64 hexadecimal characters, or a multiple of 64 for additional keys (you entered {}).",
            bytes.len() * 2
        ));
    }
    let key_count = bytes.len() / 32;
    if key_count == 0 {
        return Err("Enter the transaction key.".into());
    }
    if key_count > 257 {
        return Err("Too many transaction keys were supplied (maximum 257).".into());
    }
    let mut keys = Vec::with_capacity(key_count);
    for (index, chunk) in bytes.as_chunks::<32>().0.iter().enumerate() {
        let key = PrivateKey::from_slice(chunk).map_err(|_| {
            format!(
                "Transaction key {} is not a valid Monero private key.",
                index + 1
            )
        })?;
        keys.push(SecretKey(key));
    }
    Ok(keys)
}

pub fn validate_tx_key_format(input: &str) -> Result<(), String> {
    parse_tx_keys(input).map(|_| ())
}

fn integrated_id_matches(
    address: &Address,
    tx: &Transaction,
    generator: &KeyGenerator,
) -> Option<bool> {
    let AddressType::Integrated(id) = address.addr_type else {
        return None;
    };
    let mut data = Zeroizing::new([0u8; 33]);
    data[..32].copy_from_slice(generator.rv.as_bytes());
    data[32] = 0x8d;
    let mask = Zeroizing::new(Hash::new(&data[..]).to_bytes());
    let extra = tx.prefix.extra.try_parse();
    let mut nonces = extra.0.iter().filter_map(|field| match field {
        SubField::Nonce(bytes) => Some(bytes.as_slice()),
        _ => None,
    });
    Some(
        matches!(nonces.next(), Some([1, encrypted @ ..]) if encrypted.len() == 8
        && nonces.next().is_none()
        && encrypted.iter().enumerate().all(|(i, b)| b ^ mask[i] == id[i])),
    )
}

fn decrypt_amount(
    tx: &Transaction,
    view_pair: &ViewPair,
    random: &PublicKey,
    index: usize,
    out: &TxOut,
    plain: bool,
) -> Option<u64> {
    if plain {
        return Some(out.amount.0);
    }
    let sig = tx.rct_signatures.sig.as_ref()?;
    let ecdh = sig.ecdh_info.get(index)?;
    let ct = sig.out_pk.get(index)?;
    let point = CompressedEdwardsY(ct.mask.key).decompress()?;
    match ecdh {
        EcdhInfo::Standard { mask, amount } => {
            // Mirrors Monero's ecdhDecode(v2 = false):
            //   sharedSec1 = hash_to_scalar(sharedSec)
            //   sharedSec2 = hash_to_scalar(sharedSec1)
            let generator = Derivation(KeyGenerator::from_key(view_pair, *random));
            let shared = SecretKey(generator.0.get_rvn_scalar(index));
            let sec1_raw = Hash::new(shared.0.as_bytes()).to_bytes();
            let sec1 = Scalar::from_bytes_mod_order(sec1_raw);
            let sec2_raw = Hash::new(sec1.to_bytes()).to_bytes();
            let sec2 = Scalar::from_bytes_mod_order(sec2_raw);
            let mask_scalar = Scalar::from_bytes_mod_order(mask.key) - sec1;
            let amount_scalar = Scalar::from_bytes_mod_order(amount.key) - sec2;
            let amount_bytes = amount_scalar.to_bytes();
            let mut low = [0u8; 8];
            low.copy_from_slice(&amount_bytes[..8]);
            let amount_u64 = u64::from_le_bytes(low);
            let h_bytes: [u8; 32] =
                hex::decode("8b655970153799af2aeadc9ff1add0ea6c7251d54154cfa92c173a0dd39c1f94")
                    .ok()?
                    .try_into()
                    .ok()?;
            let h_point = CompressedEdwardsY(h_bytes).decompress()?;
            let expected =
                ED25519_BASEPOINT_POINT * mask_scalar + h_point * Scalar::from(amount_u64);
            if expected != point {
                return None;
            }
            Some(amount_u64)
        }
        EcdhInfo::Bulletproof { .. } => {
            let opening = ecdh.open_commitment(view_pair, random, index, &point)?;
            Some(opening.amount.as_pico())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeOutputsError {
    Address(String),
    ViewKey(String),
    Transaction(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvePaymentError {
    Address(String),
    TxKey(String),
    Transaction(String),
}

pub fn decode_outputs(
    parsed: &ParsedTx,
    tx_hash: &str,
    address: &Address,
    view_key: &PrivateKey,
    expected_network: Network,
) -> Result<DecodeResult, DecodeOutputsError> {
    if address.network != expected_network {
        return Err(DecodeOutputsError::Address(format!(
            "Address is for {}, but this node is on {}.",
            network_label(address.network),
            network_label(expected_network)
        )));
    }
    match address.addr_type {
        AddressType::Standard | AddressType::Integrated(_) => {
            if PublicKey::from_private_key(view_key) != address.public_view {
                return Err(DecodeOutputsError::ViewKey(
                    "That private view key does not match the supplied address.".into(),
                ));
            }
        }
        AddressType::SubAddress => {
            if view_key * &address.public_spend != address.public_view {
                return Err(DecodeOutputsError::ViewKey(
                    "Subaddresses require the account's root private view key.".into(),
                ));
            }
        }
    }
    let tx = &parsed.tx;
    if tx.prefix.inputs.len() > MAX_INPUTS || tx.prefix.outputs.len() > MAX_OUTPUTS {
        return Err(DecodeOutputsError::Transaction(
            "Transaction is too large to check.".into(),
        ));
    }
    let extra = tx.prefix.extra.try_parse();
    let tx_pubkey = extra.tx_pubkey();
    let additional = extra.tx_additional_pubkeys().unwrap_or_default();
    let sig = tx.rct_signatures.sig.as_ref();
    let plain = plain_amounts(&tx.prefix, sig);
    if tx_pubkey.is_none() && !plain && additional.is_empty() {
        return Err(DecodeOutputsError::Transaction(
            "Transaction has no public key to check output ownership.".into(),
        ));
    }
    let pair = SecretPair(ViewPair {
        view: *view_key,
        spend: address.public_spend,
    });
    let vp = &pair.0;

    let mut outputs = Vec::with_capacity(tx.prefix.outputs.len());
    let mut matched_count = 0usize;
    let mut total: u128 = 0;

    let gen_main = tx_pubkey.map(|pk| Derivation(KeyGenerator::from_key(vp, pk)));
    for (i, out) in tx.prefix.outputs.iter().enumerate() {
        let public_key = output_key_hex(out);
        let mut matched_random: Option<PublicKey> = None;
        if let Some(out_key) = out.get_one_time_key() {
            if gen_main.as_ref().is_some_and(|g| g.0.check(i, out_key)) {
                matched_random = tx_pubkey;
            } else if let Some(extra_pub) = additional.get(i) {
                let gen_extra = Derivation(KeyGenerator::from_key(vp, *extra_pub));
                if gen_extra.0.check(i, out_key) {
                    matched_random = Some(*extra_pub);
                }
            }
        }
        let mut amount_atomic = plain.then(|| out.amount.0.to_string());
        let mut amount_xmr = plain.then(|| format_xmr(out.amount.0 as u128));
        let mut amount_verified = false;
        if let Some(random) = matched_random {
            matched_count += 1;
            if let Some(amount) = decrypt_amount(tx, vp, &random, i, out, plain) {
                total = total.saturating_add(amount as u128);
                amount_atomic = Some(amount.to_string());
                amount_xmr = Some(format_xmr(amount as u128));
                amount_verified = true;
            }
        }
        outputs.push(DecodedOutput {
            index: i as u32,
            public_key,
            matched: matched_random.is_some(),
            amount_atomic,
            amount_xmr,
            amount_verified,
        });
    }

    Ok(DecodeResult {
        payment_id_matches: gen_main
            .as_ref()
            .and_then(|g| integrated_id_matches(address, tx, &g.0)),
        tx_hash: tx_hash.to_string(),
        address: address.to_string(),
        address_type: address_type_label(address.addr_type).to_string(),
        network: network_label(address.network).to_string(),
        tx_pubkey: tx_pubkey.map(|pk| hex::encode(pk.as_bytes())),
        outputs,
        matched_count,
        total_atomic: total.to_string(),
        total_xmr: format_xmr(total),
        in_pool: false,
        block_height: None,
        confirmations: None,
        double_spend_seen: false,
    })
}

pub fn prove_payment(
    parsed: &ParsedTx,
    tx_hash: &str,
    address: &Address,
    tx_key_hex: &str,
    expected_network: Network,
) -> Result<ProveResult, ProvePaymentError> {
    if address.network != expected_network {
        return Err(ProvePaymentError::Address(format!(
            "Address is for {}, but this node is on {}.",
            network_label(address.network),
            network_label(expected_network)
        )));
    }
    let tx = &parsed.tx;
    if tx.prefix.inputs.len() > MAX_INPUTS || tx.prefix.outputs.len() > MAX_OUTPUTS {
        return Err(ProvePaymentError::Transaction(
            "Transaction is too large to check.".into(),
        ));
    }
    let extra = tx.prefix.extra.try_parse();
    let tx_pubkey = extra.tx_pubkey().ok_or_else(|| {
        ProvePaymentError::Transaction(
            "Transaction has no public key to verify against. Public amounts are shown on the transaction page."
                .into(),
        )
    })?;
    let additional = extra.tx_additional_pubkeys().unwrap_or_default();

    let keys = parse_tx_keys(tx_key_hex).map_err(ProvePaymentError::TxKey)?;
    if keys.len() != 1 && keys.len() != additional.len() + 1 {
        if additional.is_empty() {
            return Err(ProvePaymentError::TxKey(
                "Transaction key must be a single 32-byte private key.".into(),
            ));
        }
        return Err(ProvePaymentError::TxKey(format!(
            "This transaction needs {} transaction keys: the main key followed by one key for each additional public key, as concatenated hex (you supplied {}).",
            additional.len() + 1,
            keys.len()
        )));
    }
    if PublicKey::from_private_key(&keys[0].0) != tx_pubkey
        && !(matches!(address.addr_type, AddressType::SubAddress)
            && keys[0].0 * &address.public_spend == tx_pubkey)
    {
        return Err(ProvePaymentError::TxKey(
            "That transaction private key does not match this transaction's public key.".into(),
        ));
    }

    let main_vp = SecretPair(ViewPair {
        view: keys[0].0,
        spend: address.public_spend,
    });
    let main_gen = Derivation(KeyGenerator::from_key(&main_vp.0, address.public_view));

    let sig = tx.rct_signatures.sig.as_ref();
    let plain = plain_amounts(&tx.prefix, sig);
    let mut outputs: Vec<ProveOutput> = vec![];
    let mut total: u128 = 0;

    for (i, out) in tx.prefix.outputs.iter().enumerate() {
        let public_key = output_key_hex(out);
        let out_key = match out.get_one_time_key() {
            Some(k) => k,
            None => continue,
        };
        let extra_vp;
        let vp = if main_gen.0.check(i, out_key) {
            &main_vp.0
        } else if let (Some(key), Some(public)) = (keys.get(i + 1), additional.get(i)) {
            extra_vp = SecretPair(ViewPair {
                view: key.0,
                spend: address.public_spend,
            });
            let gen_extra = Derivation(KeyGenerator::from_key(&extra_vp.0, address.public_view));
            if !gen_extra.0.check(i, out_key) {
                continue;
            }
            let expected = match address.addr_type {
                AddressType::SubAddress => key.0 * &address.public_spend,
                _ => PublicKey::from_private_key(&key.0),
            };
            if expected != *public {
                return Err(ProvePaymentError::TxKey(
                    "An additional transaction key does not match this transaction.".into(),
                ));
            }
            &extra_vp.0
        } else {
            continue;
        };
        let amount =
            decrypt_amount(tx, vp, &address.public_view, i, out, plain).ok_or_else(|| {
                ProvePaymentError::Transaction(
                    "A matched output could not be decrypted and verified.".into(),
                )
            })?;
        total = total.saturating_add(amount as u128);
        outputs.push(ProveOutput {
            index: i as u32,
            public_key,
            amount_atomic: amount.to_string(),
            amount_xmr: format_xmr(amount as u128),
        });
    }

    if outputs.is_empty() && keys.len() == 1 && !additional.is_empty() {
        return Err(ProvePaymentError::TxKey(
            "No outputs matched the main transaction key. Include the additional transaction keys to check all outputs."
                .into(),
        ));
    }
    let payment_id_matches = integrated_id_matches(address, tx, &main_gen.0);
    Ok(ProveResult {
        payment_id_matches,
        tx_hash: tx_hash.to_string(),
        address: address.to_string(),
        address_type: address_type_label(address.addr_type).to_string(),
        network: network_label(address.network).to_string(),
        found: !outputs.is_empty() && payment_id_matches != Some(false),
        outputs,
        total_atomic: total.to_string(),
        total_xmr: format_xmr(total),
        in_pool: false,
        block_height: None,
        block_timestamp: None,
        confirmations: None,
        double_spend_seen: false,
    })
}

pub fn inspect_raw_tx(raw_hex: &str) -> Result<TxDetail, String> {
    let raw = raw_hex.trim();
    if raw.is_empty() {
        return Err("Enter raw transaction hex.".into());
    }
    let parsed = parse_tx_hex(raw).map_err(|message| match message.as_str() {
        "empty hex input" | "empty transaction data" => "Enter raw transaction hex.".into(),
        "input contains non-hexadecimal characters" | "invalid hex input" => {
            "Raw transaction hex contains non-hexadecimal characters.".into()
        }
        "hex input has an odd number of characters" => {
            "Raw transaction hex has an odd number of characters.".into()
        }
        "could not decode transaction prefix" => {
            "Could not decode a transaction from this hex. Check that you pasted the complete signed transaction."
                .into()
        }
        "could not decode RingCT base" => {
            "Could not decode the RingCT data in this transaction.".into()
        }
        "unexpected trailing transaction data" => {
            "Raw transaction hex has extra data after the transaction. Paste only one transaction."
                .into()
        }
        _ => format!("Could not decode raw transaction: {message}."),
    })?;
    if parsed.partial {
        return Err("Could not decode a complete signed transaction; this looks like a pruned or incomplete transaction.".into());
    }
    let hash = parsed
        .hash_hex()
        .ok_or_else(|| "Could not compute the transaction hash.".to_string())?;
    let mut detail = build_tx_detail(&parsed, None, None, 0);
    detail.hash = hash;
    Ok(detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use curve25519_dalek::edwards::EdwardsPoint;
    use monero::VarInt;
    use monero::blockdata::transaction::{KeyImage, RawExtraField};
    use monero::cryptonote::hash::Hash8;
    use monero::util::amount::Amount;
    use monero::util::ringct::{CtKey, Key, RctSig};

    fn key(byte: u8) -> PrivateKey {
        PrivateKey::from_slice(&[byte; 32]).expect("canonical test scalar")
    }

    fn h_point() -> EdwardsPoint {
        let bytes: [u8; 32] =
            hex::decode("8b655970153799af2aeadc9ff1add0ea6c7251d54154cfa92c173a0dd39c1f94")
                .unwrap()
                .try_into()
                .unwrap();
        CompressedEdwardsY(bytes).decompress().unwrap()
    }

    fn make_tx(
        r: &PrivateKey,
        v: &PrivateKey,
        s: &PrivateKey,
        amount: u64,
        index: usize,
        bulletproof: bool,
    ) -> (Transaction, Address) {
        let spend_pub = PublicKey::from_private_key(s);
        let view_pub = PublicKey::from_private_key(v);
        let address = Address::standard(Network::Mainnet, spend_pub, view_pub);
        let tx_pub = PublicKey::from_private_key(r);
        let vp = ViewPair {
            view: *v,
            spend: spend_pub,
        };
        let kg = KeyGenerator::from_key(&vp, tx_pub);
        let out_pk = kg.one_time_key(index);
        let out_key: [u8; 32] = out_pk.as_bytes().try_into().unwrap();
        let shared = kg.get_rvn_scalar(index);
        let h = h_point();

        let (rct_type, ecdh, commitment) = if bulletproof {
            let mut amount_key = b"amount".to_vec();
            amount_key.extend_from_slice(shared.as_bytes());
            let factor = Hash::new(&amount_key).to_bytes();
            let plain = amount.to_le_bytes();
            let mut cipher = [0u8; 8];
            for i in 0..8 {
                cipher[i] = plain[i] ^ factor[i];
            }
            let mask_pk = Hash::hash_to_scalar({
                let mut v = b"commitment_mask".to_vec();
                v.extend_from_slice(shared.as_bytes());
                v
            });
            let commitment = ED25519_BASEPOINT_POINT * mask_pk.scalar + h * Scalar::from(amount);
            let hash8: Hash8 = deserialize(&cipher).unwrap();
            (
                RctType::BulletproofPlus,
                EcdhInfo::Bulletproof { amount: hash8 },
                commitment,
            )
        } else {
            // hash_to_scalar(shared) then hash_to_scalar(sec1)
            let sec1 = Hash::hash_to_scalar(shared.as_bytes());
            let sec2 = Hash::hash_to_scalar(sec1.as_bytes());
            let mask_plan = Scalar::from(11u64);
            let mask_cipher = (mask_plan + sec1.scalar).to_bytes();
            let amount_cipher = (Scalar::from(amount) + sec2.scalar).to_bytes();
            let commitment = ED25519_BASEPOINT_POINT * mask_plan + h * Scalar::from(amount);
            (
                RctType::Full,
                EcdhInfo::Standard {
                    mask: Key { key: mask_cipher },
                    amount: Key { key: amount_cipher },
                },
                commitment,
            )
        };

        let mut extra = vec![0x01u8];
        extra.extend_from_slice(tx_pub.as_bytes());
        let base = RctSigBase {
            rct_type,
            txn_fee: Amount::from_pico(12345),
            pseudo_outs: vec![],
            ecdh_info: vec![ecdh],
            out_pk: vec![CtKey {
                mask: Key {
                    key: commitment.compress().to_bytes(),
                },
            }],
        };
        let tx = Transaction {
            prefix: TransactionPrefix {
                version: VarInt(2),
                unlock_time: VarInt(0),
                inputs: vec![TxIn::ToKey {
                    amount: VarInt(0),
                    key_offsets: vec![VarInt(0)],
                    k_image: KeyImage {
                        image: Hash::null(),
                    },
                }],
                outputs: vec![TxOut {
                    amount: VarInt(0),
                    target: TxOutTarget::ToKey { key: out_key },
                }],
                extra: RawExtraField(extra),
            },
            signatures: vec![],
            rct_signatures: RctSig {
                sig: Some(base),
                p: None,
            },
        };
        (tx, address)
    }

    fn parsed(tx: Transaction) -> ParsedTx {
        ParsedTx {
            tx,
            size: 100,
            partial: false,
        }
    }

    #[test]
    fn verification_rejects_mislabeled_or_incomplete_transactions() {
        let mut rpc = TxRpc {
            as_hex: format!("010001ff00010102{}00", "01".repeat(32)),
            ..Default::default()
        };
        let hash = parse_tx_rpc(&rpc).unwrap().hash_hex().unwrap();
        assert!(verified_tx(&rpc, &hash).is_ok());
        rpc.tx_hash = "a".repeat(64);
        assert!(verified_tx(&rpc, &rpc.tx_hash).is_err());
        rpc.as_hex.clear();
        rpc.pruned_as_hex = include_str!("../tests/fixtures/pruned.hex").trim().into();
        assert!(verified_tx(&rpc, &rpc.tx_hash).is_err());
    }

    #[test]
    fn decode_and_prove_standard_ringct() {
        let r = key(3);
        let v = key(5);
        let s = key(7);
        let (tx, address) = make_tx(&r, &v, &s, 1_234_567_890_123, 0, false);
        let p = parsed(tx);
        let res = decode_outputs(&p, "aa", &address, &v, Network::Mainnet).unwrap();
        assert_eq!(res.matched_count, 1);
        assert_eq!(res.total_atomic, "1234567890123");
        let key_hex = hex::encode(r.as_bytes());
        let proof = prove_payment(&p, "aa", &address, &key_hex, Network::Mainnet).unwrap();
        assert!(proof.found);
        assert_eq!(proof.total_atomic, "1234567890123");
        assert_eq!(proof.outputs.len(), 1);
        let page = crate::design::prove_result_page(&proof, None);
        assert!(page.body.contains("Unknown"));
        assert!(!page.body.contains(">confirmed<") && !page.body.contains(">mempool<"));
    }

    #[test]
    fn decode_and_prove_bulletproof_plus() {
        let r = key(4);
        let v = key(6);
        let s = key(8);
        let (tx, address) = make_tx(&r, &v, &s, 987_654_321_000, 0, true);
        let p = parsed(tx);
        let res = decode_outputs(&p, "bb", &address, &v, Network::Mainnet).unwrap();
        assert_eq!(res.matched_count, 1);
        assert_eq!(res.total_atomic, "987654321000");
        assert!(res.outputs[0].amount_verified);
        let key_hex = hex::encode(r.as_bytes());
        let proof = prove_payment(&p, "bb", &address, &key_hex, Network::Mainnet).unwrap();
        assert!(proof.found);
        assert_eq!(proof.total_atomic, "987654321000");
    }

    fn make_tx_for_address(
        r: &PrivateKey,
        address: &Address,
        amount: u64,
        index: usize,
        bulletproof: bool,
        additional_pubkey: Option<PublicKey>,
    ) -> Transaction {
        let tx_pub = PublicKey::from_private_key(r);
        let vp = ViewPair {
            view: *r,
            spend: address.public_spend,
        };
        let kg = KeyGenerator::from_key(&vp, address.public_view);
        let out_pk = kg.one_time_key(index);
        let out_key: [u8; 32] = out_pk.as_bytes().try_into().unwrap();
        let shared = kg.get_rvn_scalar(index);
        let h = h_point();
        let (rct_type, ecdh, commitment) = if bulletproof {
            let mut amount_key = b"amount".to_vec();
            amount_key.extend_from_slice(shared.as_bytes());
            let factor = Hash::new(&amount_key).to_bytes();
            let plain = amount.to_le_bytes();
            let mut cipher = [0u8; 8];
            for i in 0..8 {
                cipher[i] = plain[i] ^ factor[i];
            }
            let mask_pk = Hash::hash_to_scalar({
                let mut v = b"commitment_mask".to_vec();
                v.extend_from_slice(shared.as_bytes());
                v
            });
            let commitment = ED25519_BASEPOINT_POINT * mask_pk.scalar + h * Scalar::from(amount);
            let hash8: Hash8 = deserialize(&cipher).unwrap();
            (
                RctType::BulletproofPlus,
                EcdhInfo::Bulletproof { amount: hash8 },
                commitment,
            )
        } else {
            let sec1 = Hash::hash_to_scalar(shared.as_bytes());
            let sec2 = Hash::hash_to_scalar(sec1.as_bytes());
            let mask_plan = Scalar::from(11u64);
            let mask_cipher = (mask_plan + sec1.scalar).to_bytes();
            let amount_cipher = (Scalar::from(amount) + sec2.scalar).to_bytes();
            let commitment = ED25519_BASEPOINT_POINT * mask_plan + h * Scalar::from(amount);
            (
                RctType::Full,
                EcdhInfo::Standard {
                    mask: Key { key: mask_cipher },
                    amount: Key { key: amount_cipher },
                },
                commitment,
            )
        };
        let mut extra = vec![0x01u8];
        extra.extend_from_slice(tx_pub.as_bytes());
        if let Some(add_pub) = additional_pubkey {
            extra.push(0x04);
            extra.push(0x01);
            extra.extend_from_slice(add_pub.as_bytes());
        }
        let base = RctSigBase {
            rct_type,
            txn_fee: Amount::from_pico(12345),
            pseudo_outs: vec![],
            ecdh_info: vec![ecdh],
            out_pk: vec![CtKey {
                mask: Key {
                    key: commitment.compress().to_bytes(),
                },
            }],
        };
        Transaction {
            prefix: TransactionPrefix {
                version: VarInt(2),
                unlock_time: VarInt(0),
                inputs: vec![TxIn::ToKey {
                    amount: VarInt(0),
                    key_offsets: vec![VarInt(0)],
                    k_image: KeyImage {
                        image: Hash::null(),
                    },
                }],
                outputs: vec![TxOut {
                    amount: VarInt(0),
                    target: TxOutTarget::ToKey { key: out_key },
                }],
                extra: RawExtraField(extra),
            },
            signatures: vec![],
            rct_signatures: RctSig {
                sig: Some(base),
                p: None,
            },
        }
    }

    #[test]
    fn subaddress_decode_and_proof() {
        use monero::KeyPair;
        use monero::cryptonote::subaddress::{Index, get_secret_keys, get_spend_public_key};

        let r = key(3);
        let v = key(5);
        let s = key(7);
        let root_vp = ViewPair {
            view: v,
            spend: PublicKey::from_private_key(&s),
        };
        let index = Index { major: 0, minor: 1 };
        let spend_i = get_spend_public_key(&root_vp, index);
        let sub_keys = get_secret_keys(&KeyPair { view: v, spend: s }, index);
        let view_i = PublicKey::from_private_key(&sub_keys.view);
        let addr = Address::subaddress(Network::Mainnet, spend_i, view_i);

        let mut tx = make_tx_for_address(&r, &addr, 42_000_000, 0, true, None);
        tx.prefix.extra.0[1..33].copy_from_slice((r * &spend_i).as_bytes());
        let p = parsed(tx);
        assert!(decode_outputs(&p, "dd", &addr, &sub_keys.view, Network::Mainnet).is_err());
        assert_eq!(
            decode_outputs(&p, "dd", &addr, &v, Network::Mainnet)
                .unwrap()
                .total_atomic,
            "42000000"
        );

        // Sender proof uses the tx key and the subaddress public keys.
        let proof = prove_payment(
            &p,
            "dd",
            &addr,
            &hex::encode(r.as_bytes()),
            Network::Mainnet,
        )
        .unwrap();
        assert!(proof.found);
        assert_eq!(proof.total_atomic, "42000000");

        // Mixed destinations use an independent main key and one public key per output.
        let additional = r * &spend_i;
        let main = key(8);
        let (mut tx2, standard) = make_tx(&main, &v, &s, 500, 0, true);
        let mut sub = make_tx_for_address(&r, &addr, 42_000_000, 1, true, Some(additional));
        tx2.prefix.outputs.append(&mut sub.prefix.outputs);
        let sig = tx2.rct_signatures.sig.as_mut().unwrap();
        let sub_sig = sub.rct_signatures.sig.as_mut().unwrap();
        sig.ecdh_info.append(&mut sub_sig.ecdh_info);
        sig.out_pk.append(&mut sub_sig.out_pk);
        tx2.prefix.extra.0.extend([4, 2]);
        tx2.prefix
            .extra
            .0
            .extend(PublicKey::from_private_key(&key(4)).as_bytes());
        tx2.prefix.extra.0.extend(additional.as_bytes());
        let p2 = parsed(tx2);
        let with_root_view = decode_outputs(&p2, "ee", &addr, &v, Network::Mainnet).unwrap();
        assert_eq!(with_root_view.matched_count, 1);
        assert_eq!(with_root_view.total_atomic, "42000000");
        let main_hex = hex::encode(main.as_bytes());
        assert!(
            prove_payment(&p2, "ee", &standard, &main_hex, Network::Mainnet)
                .unwrap()
                .found
        );
        let keys = format!(
            "{main_hex}{}{}",
            hex::encode(key(4).as_bytes()),
            hex::encode(r.as_bytes())
        );
        assert_eq!(
            prove_payment(&p2, "ee", &addr, &keys, Network::Mainnet)
                .unwrap()
                .total_atomic,
            "42000000"
        );
    }

    #[test]
    fn integrated_proof_requires_matching_payment_id() {
        let (r, v, s) = (key(3), key(5), key(7));
        let (mut tx, addr) = make_tx(&r, &v, &s, 500, 0, true);
        let id = monero::util::address::PaymentId::from_slice(&[42; 8]);
        let integrated =
            Address::integrated(Network::Mainnet, addr.public_spend, addr.public_view, id);
        let inspected =
            crate::design::explore::address(&parse_address(&integrated.to_string()).unwrap(), None);
        assert!(inspected.body.contains("2a2a2a2a2a2a2a2a"));
        let prove = |tx| {
            prove_payment(
                &parsed(tx),
                "tx",
                &integrated,
                &hex::encode(r.as_bytes()),
                Network::Mainnet,
            )
            .unwrap()
        };
        assert!(!prove(tx.clone()).found);
        let mut derivation = (v * &PublicKey::from_private_key(&r))
            .point
            .decompress()
            .unwrap()
            .mul_by_cofactor()
            .compress()
            .to_bytes()
            .to_vec();
        derivation.push(0x8d);
        tx.prefix.extra.0.extend([2, 9, 1]);
        tx.prefix
            .extra
            .0
            .extend(Hash::new(derivation).to_bytes()[..8].iter().map(|b| b ^ 42));
        assert!(prove(tx.clone()).found);
        *tx.prefix.extra.0.last_mut().unwrap() ^= 1;
        assert!(!prove(tx).found);
    }

    #[test]
    fn pruned_mainnet_transaction_retains_base_without_claiming_full_hex() {
        let rpc = TxRpc {
            tx_hash: "e4516854a5984eaf5f8750ac7af41d1e0b2c602a2297a673001e8c0af88eba11".into(),
            pruned_as_hex: include_str!("../tests/fixtures/pruned.hex").trim().into(),
            ..Default::default()
        };
        let p = parse_tx_rpc(&rpc).unwrap();
        let detail = build_tx_detail(&p, Some(&rpc), None, 3000000);
        assert!(detail.pruned_partial && !detail.raw_available);
        assert!(raw_tx_hex(&rpc).is_none() && p.hash_hex().is_none());
        assert_eq!(
            (detail.size, detail.inputs.len(), detail.outputs.len()),
            (360, 2, 2)
        );
        assert_eq!(detail.inputs[0].ring_indices.len(), 16);
        assert_eq!(detail.rct_type_code, Some(6));
        assert_eq!(detail.fee_atomic.as_deref(), Some("710080000"));
        assert!(parse_tx_hex(&format!("{}ff", rpc.pruned_as_hex)).is_err());
    }

    #[test]
    fn public_miner_amount_without_key_is_not_a_payment_proof() {
        let (r, v, s) = (key(3), key(5), key(7));
        let (mut tx, addr) = make_tx(&r, &v, &s, 500, 0, true);
        tx.prefix.inputs = vec![TxIn::Gen { height: VarInt(1) }];
        tx.prefix.outputs[0].amount = VarInt(500);
        tx.prefix.extra.0.clear();
        tx.rct_signatures = Default::default();
        let p = parsed(tx);
        let result = decode_outputs(&p, "tx", &addr, &v, Network::Mainnet).unwrap();
        assert_eq!(result.outputs[0].amount_atomic.as_deref(), Some("500"));
        assert_eq!(result.matched_count, 0);
        assert!(result.tx_pubkey.is_none());
        assert!(
            prove_payment(
                &p,
                "tx",
                &addr,
                &hex::encode(r.as_bytes()),
                Network::Mainnet
            )
            .is_err()
        );
    }

    #[test]
    fn matched_output_with_missing_commitment_is_a_subtotal() {
        let (r, v, s) = (key(3), key(5), key(7));
        let (mut tx, addr) = make_tx(&r, &v, &s, 500, 0, true);
        tx.rct_signatures.sig.as_mut().unwrap().out_pk.clear();
        let result = decode_outputs(&parsed(tx), "tx", &addr, &v, Network::Mainnet).unwrap();
        assert_eq!(result.matched_count, 1);
        let page = crate::design::decode_result_page(&result, None);
        assert!(page.body.contains("Verified subtotal"));
        assert!(!page.body.contains("Total received"));
    }

    #[test]
    fn legacy_amount_namespaces_and_fee() {
        let (mut tx, _) = make_tx(&key(3), &key(5), &key(7), 500, 0, true);
        tx.prefix.version = VarInt(1);
        tx.rct_signatures = Default::default();
        tx.prefix.inputs = [220, 300]
            .map(|value| TxIn::ToKey {
                amount: VarInt(value),
                key_offsets: vec![VarInt(7)],
                k_image: KeyImage {
                    image: Hash::null(),
                },
            })
            .into();
        tx.prefix.outputs[0].amount = VarInt(500);
        let outs = HashMap::from([220, 300].map(|amount| {
            (
                (amount, 7),
                OutInfo {
                    height: amount,
                    ..Default::default()
                },
            )
        }));
        let detail = build_tx_detail(&parsed(tx), None, Some(&outs), 310);
        assert_eq!(detail.fee_atomic.as_deref(), Some("20"));
        assert_eq!(detail.inputs[0].ring_members[0].height, Some(220));
        assert_eq!(detail.inputs[0].ring_members[0].age_blocks, Some(90));
        assert_eq!(
            detail.inputs[0].ring_members[0].age_time.as_deref(),
            Some("3h")
        );
        assert_eq!(detail.inputs[1].ring_members[0].height, Some(300));
    }

    #[test]
    fn wrong_view_key_and_wrong_tx_key_fail() {
        let r = key(3);
        let v = key(5);
        let s = key(7);
        let (tx, address) = make_tx(&r, &v, &s, 5000, 0, true);
        let p = parsed(tx);
        let wrong_view = key(9);
        assert!(decode_outputs(&p, "cc", &address, &wrong_view, Network::Mainnet).is_err());
        let wrong_tx_key = hex::encode(key(9).as_bytes());
        assert!(prove_payment(&p, "cc", &address, &wrong_tx_key, Network::Mainnet).is_err());
    }
}
