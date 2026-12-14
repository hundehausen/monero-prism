use crate::cache::{Cache, json_size};
use crate::config::{Config, EndpointConfig, RpcAuth};
use reqwest::header::{AUTHORIZATION, HeaderValue, WWW_AUTHENTICATE};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Semaphore;

const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const TX_CHUNK: usize = 50;
const OUTS_CHUNK: usize = 100;
pub type OutputId = (u64, u64);
pub const MAX_RING_OUTPUTS: usize = 4096;

#[derive(Debug, Clone)]
pub enum RpcError {
    Unreachable,
    Timeout,
    Http(u16),
    Daemon { code: i64, message: String },
    Unsupported,
    Busy,
    NotFound,
    InvalidData,
    ResponseTooLarge,
}

impl RpcError {
    pub fn is_unsupported(&self) -> bool {
        matches!(self, RpcError::Unsupported)
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RpcError::Unreachable => write!(f, "daemon unreachable"),
            RpcError::Timeout => write!(f, "daemon request timed out"),
            RpcError::Http(401) => write!(f, "daemon authentication failed (HTTP 401)"),
            RpcError::Http(code) => write!(f, "daemon returned HTTP {code}"),
            RpcError::Daemon { code, message } => write!(f, "daemon error {code}: {message}"),
            RpcError::Unsupported => write!(f, "method not available on this daemon"),
            RpcError::Busy => write!(f, "daemon busy"),
            RpcError::NotFound => write!(f, "not found"),
            RpcError::InvalidData => write!(f, "invalid data from daemon"),
            RpcError::ResponseTooLarge => write!(f, "daemon response too large"),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInfo {
    pub height: u64,
    pub top_block_hash: String,
    pub difficulty: u64,
    pub difficulty_top64: u64,
    pub wide_difficulty: String,
    pub cumulative_difficulty: u64,
    pub cumulative_difficulty_top64: u64,
    pub wide_cumulative_difficulty: String,
    pub tx_count: u64,
    pub tx_pool_size: u64,
    pub alt_blocks_count: u64,
    pub incoming_connections_count: u64,
    pub outgoing_connections_count: u64,
    pub rpc_connections_count: u64,
    pub white_peerlist_size: u64,
    pub grey_peerlist_size: u64,
    pub database_size: u64,
    pub free_space: u64,
    pub start_time: u64,
    pub target: u64,
    pub target_height: u64,
    pub block_size_limit: u64,
    pub block_size_median: u64,
    pub block_weight_limit: u64,
    pub block_weight_median: u64,
    pub adjusted_time: u64,
    pub synchronized: bool,
    pub busy_syncing: bool,
    pub offline: bool,
    pub untrusted: bool,
    pub mainnet: bool,
    pub testnet: bool,
    pub stagenet: bool,
    pub nettype: String,
    pub restricted: bool,
    pub version: String,
    pub status: String,
    pub top_hash: String,
    pub update_available: bool,
    pub credits: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockHeader {
    pub block_size: u64,
    pub block_weight: u64,
    pub cumulative_difficulty: u64,
    pub cumulative_difficulty_top64: u64,
    pub depth: u64,
    pub difficulty: u64,
    pub difficulty_top64: u64,
    pub hash: String,
    pub height: u64,
    pub long_term_weight: u64,
    pub major_version: u64,
    pub minor_version: u64,
    pub miner_tx_hash: Option<String>,
    pub nonce: u64,
    pub num_txes: u64,
    pub orphan_status: bool,
    pub pow_hash: String,
    pub prev_hash: String,
    pub reward: u64,
    pub timestamp: u64,
    pub wide_cumulative_difficulty: String,
    pub wide_difficulty: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetBlockResult {
    pub block_header: BlockHeader,
    pub json: String,
    pub blob: String,
    pub miner_tx_hash: Option<String>,
    pub tx_hashes: Vec<String>,
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TxRpc {
    pub as_hex: String,
    pub as_json: String,
    pub block_height: Option<u64>,
    pub block_timestamp: Option<u64>,
    pub confirmations: Option<u64>,
    pub double_spend_seen: Option<bool>,
    pub in_pool: Option<bool>,
    pub output_indices: Option<Vec<u64>>,
    pub prunable_as_hex: String,
    pub prunable_hash: String,
    pub pruned_as_hex: String,
    pub received_timestamp: Option<u64>,
    pub relayed: Option<bool>,
    pub tx_hash: String,
}

impl TxRpc {
    pub fn available_bytes(&self) -> u64 {
        (self
            .as_hex
            .len()
            .max(self.pruned_as_hex.len() + self.prunable_as_hex.len())
            / 2) as u64
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PoolHisto {
    pub bytes: u64,
    pub txs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PoolStats {
    pub bytes_max: u64,
    pub bytes_med: u64,
    pub bytes_min: u64,
    pub bytes_total: u64,
    pub fee_total: u64,
    pub histo: Vec<PoolHisto>,
    pub histo_98pc: u64,
    pub num_10m: u64,
    pub num_double_spends: u64,
    pub num_failing: u64,
    pub num_not_relayed: u64,
    pub oldest: u64,
    pub txs_total: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FeeEstimate {
    pub fee: u64,
    pub fees: Vec<u64>,
    pub quantization_mask: u64,
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OutInfo {
    pub height: u64,
    pub key: String,
    pub mask: String,
    pub txid: String,
    pub unlocked: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AltBlocksResult {
    pub blks_hashes: Vec<String>,
    pub status: String,
}

#[derive(Debug, Clone)]
pub enum BlockRef {
    Height(u64),
    Hash(String),
}

impl BlockRef {
    fn key(&self) -> String {
        match self {
            BlockRef::Height(h) => format!("block:h:{h}"),
            BlockRef::Hash(h) => format!("block:hash:{h}"),
        }
    }

    fn params(&self) -> Value {
        match self {
            BlockRef::Height(h) => json!({ "height": h }),
            BlockRef::Hash(h) => json!({ "hash": h }),
        }
    }
}

#[derive(Debug, Deserialize)]
struct RpcErrorObj {
    code: i64,
    #[serde(default)]
    message: String,
}

fn classify_error(method: &str, err: RpcErrorObj) -> RpcError {
    match err.code {
        -32601 | -11 | -19 | -20 => RpcError::Unsupported,
        -9 => RpcError::Busy,
        -2 if matches!(
            method,
            "get_block" | "get_block_header_by_height" | "get_block_headers_range"
        ) =>
        {
            RpcError::NotFound
        }
        -5 if matches!(method, "get_block" | "get_block_header_by_hash")
            && err
                .message
                .to_ascii_lowercase()
                .starts_with("internal error: can't get block by hash") =>
        {
            RpcError::NotFound
        }
        code => RpcError::Daemon {
            code,
            message: err.message,
        },
    }
}

fn check_status(value: &Value) -> Result<(), RpcError> {
    match value.get("status").and_then(Value::as_str) {
        Some("OK") => Ok(()),
        Some("BUSY") => Err(RpcError::Busy),
        Some(message) => Err(RpcError::Daemon {
            code: 0,
            message: message.into(),
        }),
        None => Err(RpcError::InvalidData),
    }
}

#[derive(Debug, Deserialize)]
struct RpcEnvelope {
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<RpcErrorObj>,
}

#[derive(Debug, Deserialize)]
struct HeaderWrapper {
    block_header: BlockHeader,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
struct HeadersWrapper {
    headers: Vec<BlockHeader>,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
struct GetTransactionsResult {
    txs: Vec<TxRpc>,
    status: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
struct PoolStatsWrapper {
    pool_stats: PoolStats,
    status: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
struct PoolHashesWrapper {
    tx_hashes: Vec<String>,
    status: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
struct OutsWrapper {
    outs: Vec<OutInfo>,
    status: String,
}

fn digest_header(
    response: &reqwest::Response,
    user: &str,
    password: &str,
    retry: bool,
) -> Result<HeaderValue, RpcError> {
    use http_auth::{ChallengeParser, DigestClient, PasswordParams, digest::Algorithm};
    let mut challenge = response
        .headers()
        .get_all(WWW_AUTHENTICATE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(ChallengeParser::new)
        .flatten()
        .filter_map(|c| DigestClient::try_from(&c).ok())
        .filter(|c| !retry || c.stale())
        .max_by_key(|c| (c.algorithm() != Algorithm::Md5, !c.session()))
        .ok_or(RpcError::Http(401))?;
    let value = challenge
        .respond(&PasswordParams {
            username: user,
            password,
            method: "POST",
            uri: response.url().path(),
            body: None,
        })
        .map_err(|_| RpcError::Http(401))?;
    let mut header = HeaderValue::from_str(&value).map_err(|_| RpcError::Http(401))?;
    header.set_sensitive(true);
    Ok(header)
}

pub(crate) fn http_client_builder() -> reqwest::ClientBuilder {
    // The scratch image has no system certificate store.
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("AWS-LC supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    reqwest::Client::builder().tls_backend_preconfigured(tls)
}

fn transport_error(error: reqwest::Error) -> RpcError {
    if error.is_timeout() {
        RpcError::Timeout
    } else {
        RpcError::Unreachable
    }
}

pub struct Rpc {
    auth: RpcAuth,
    clients: std::sync::Mutex<Vec<reqwest::Client>>,
    proxy: Option<reqwest::Proxy>,
    primary: EndpointConfig,
    unrestricted: Option<EndpointConfig>,
    primary_is_unrestricted: AtomicBool,
    sem: Arc<Semaphore>,
    cache: Arc<Cache>,
    timeout: Duration,
    flights: std::sync::Mutex<HashMap<String, std::sync::Weak<tokio::sync::Mutex<()>>>>,
}

impl Rpc {
    pub fn new(cfg: &Config, cache: Arc<Cache>) -> Result<Rpc, String> {
        let (primary, unrestricted, primary_is_unrestricted) =
            match (&cfg.restricted, &cfg.unrestricted) {
                (Some(r), Some(u)) => (r.clone(), Some(u.clone()), false),
                (Some(r), None) => (r.clone(), None, false),
                (None, Some(u)) => (u.clone(), Some(u.clone()), true),
                (None, None) => return Err("no monerod RPC endpoint configured".into()),
            };

        let proxy = cfg
            .proxy
            .as_ref()
            .map(reqwest::Proxy::all)
            .transpose()
            .map_err(|_| "could not configure MONEROD_PROXY".to_string())?;

        Ok(Rpc {
            auth: cfg.auth.clone(),
            clients: Default::default(),
            proxy,
            primary,
            unrestricted,
            primary_is_unrestricted: AtomicBool::new(primary_is_unrestricted),
            sem: Arc::new(Semaphore::new(cfg.max_rpc_inflight)),
            cache,
            timeout: cfg.rpc_timeout,
            flights: Default::default(),
        })
    }

    pub fn extra_configured(&self) -> bool {
        self.unrestricted.is_some() || self.primary_is_unrestricted.load(Ordering::Acquire)
    }

    fn extra_endpoint(&self) -> Option<EndpointConfig> {
        if let Some(ep) = &self.unrestricted {
            Some(ep.clone())
        } else if self.primary_is_unrestricted.load(Ordering::Acquire) {
            Some(self.primary.clone())
        } else {
            None
        }
    }

    // monerod keeps the nonce on the connection. Lease one HTTP/1 pool per
    // in-flight exchange so another request cannot take its connection.
    fn client(&self) -> Result<reqwest::Client, RpcError> {
        if let Some(client) = self.clients.lock().unwrap().pop() {
            return Ok(client);
        }
        let mut builder = http_client_builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(self.timeout)
            .pool_max_idle_per_host(1)
            .redirect(reqwest::redirect::Policy::none());
        if let Some(proxy) = &self.proxy {
            builder = builder.proxy(proxy.clone());
        }
        builder.build().map_err(transport_error)
    }

    async fn post(
        &self,
        http: &reqwest::Client,
        url: &str,
        body: &Value,
    ) -> Result<reqwest::Response, RpcError> {
        let request = http.post(url).json(body);
        let (user, password) = match &self.auth {
            RpcAuth::Anonymous => return request.send().await.map_err(transport_error),
            RpcAuth::Basic { user, password } => {
                return request
                    .basic_auth(user, Some(password))
                    .send()
                    .await
                    .map_err(transport_error);
            }
            RpcAuth::Digest { user, password } => (user, password),
        };
        let mut response = request
            .try_clone()
            .ok_or(RpcError::InvalidData)?
            .send()
            .await
            .map_err(transport_error)?;
        for retry in [false, true] {
            if response.status() != 401 {
                break;
            }
            let header = digest_header(&response, user, password, retry)?;
            // Consume the challenge body before reusing the connection.
            let mut remaining = 16 * 1024usize;
            while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
                remaining = remaining
                    .checked_sub(chunk.len())
                    .ok_or(RpcError::ResponseTooLarge)?;
            }
            response = request
                .try_clone()
                .ok_or(RpcError::InvalidData)?
                .header(AUTHORIZATION, header)
                .send()
                .await
                .map_err(transport_error)?;
        }
        Ok(response)
    }

    async fn send_bytes(&self, url: String, body: &Value) -> Result<Vec<u8>, RpcError> {
        let permit =
            match tokio::time::timeout(self.timeout, self.sem.clone().acquire_owned()).await {
                Ok(Ok(p)) => p,
                Ok(Err(_)) => return Err(RpcError::Unreachable),
                Err(_) => return Err(RpcError::Timeout),
            };
        let client = self.client()?;
        let result = tokio::time::timeout(self.timeout, async {
            let mut resp = self.post(&client, &url, body).await?;
            let status = resp.status();
            if !status.is_success() {
                return Err(match status.as_u16() {
                    404 => RpcError::Unsupported,
                    code => RpcError::Http(code),
                });
            }
            if let Some(len) = resp.content_length()
                && len > MAX_RESPONSE_BYTES as u64
            {
                return Err(RpcError::ResponseTooLarge);
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = resp.chunk().await.map_err(transport_error)? {
                if chunk.len() > MAX_RESPONSE_BYTES - bytes.len() {
                    return Err(RpcError::ResponseTooLarge);
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(bytes)
        })
        .await;
        self.clients.lock().unwrap().push(client);
        drop(permit);
        match result {
            Ok(v) => v,
            Err(_) => Err(RpcError::Timeout),
        }
    }

    async fn call_json<T: DeserializeOwned>(
        &self,
        ep: &EndpointConfig,
        method: &str,
        params: Value,
    ) -> Result<T, RpcError> {
        let url = format!("{}/json_rpc", ep.url);
        let body = json!({ "jsonrpc": "2.0", "id": "0", "method": method, "params": params });
        let bytes = self.send_bytes(url, &body).await?;
        let env: RpcEnvelope = serde_json::from_slice(&bytes).map_err(|_| RpcError::InvalidData)?;
        if let Some(err) = env.error {
            return Err(classify_error(method, err));
        }
        let result = env.result.ok_or(RpcError::InvalidData)?;
        check_status(&result)?;
        serde_json::from_value(result).map_err(|_| RpcError::InvalidData)
    }

    async fn call_http<T: DeserializeOwned>(
        &self,
        ep: &EndpointConfig,
        path: &str,
        body: Value,
    ) -> Result<T, RpcError> {
        let url = format!("{}{}", ep.url, path);
        let bytes = self.send_bytes(url, &body).await?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| RpcError::InvalidData)?;
        if let Some(err) = value.get("error") {
            return Err(classify_error(
                path,
                serde_json::from_value(err.clone()).map_err(|_| RpcError::InvalidData)?,
            ));
        }
        check_status(&value)?;
        serde_json::from_value(value).map_err(|_| RpcError::InvalidData)
    }

    async fn json_primary<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Value,
    ) -> Result<T, RpcError> {
        self.call_json(&self.primary, method, params).await
    }

    async fn http_primary<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Value,
    ) -> Result<T, RpcError> {
        self.call_http(&self.primary, path, body).await
    }

    // Only active requests keep a strong reference. Cancellation releases the lock too.
    fn flight(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut flights = self.flights.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lock) = flights.get(key).and_then(std::sync::Weak::upgrade) {
            return lock;
        }
        flights.retain(|_, lock| lock.strong_count() > 0);
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        flights.insert(key.to_owned(), Arc::downgrade(&lock));
        lock
    }

    pub async fn get_info(&self) -> Result<Arc<GetInfo>, RpcError> {
        let _guard = self.flight("info").lock_owned().await;
        if let Some(v) = self.cache.get::<GetInfo>("info") {
            self.primary_is_unrestricted
                .store(!v.restricted, Ordering::Release);
            return Ok(v);
        }
        let info: GetInfo = self.json_primary("get_info", json!({})).await?;
        self.primary_is_unrestricted
            .store(!info.restricted, Ordering::Release);
        let bytes = json_size(&info);
        let arc = Arc::new(info);
        self.cache
            .insert("info", arc.clone(), bytes, Duration::from_secs(5));
        Ok(arc)
    }

    pub async fn get_info_extra(&self) -> Option<Arc<GetInfo>> {
        let ep = self.extra_endpoint()?;
        if ep.url == self.primary.url {
            return self.get_info().await.ok().filter(|i| !i.restricted);
        }
        let _guard = self.flight("info_extra").lock_owned().await;
        if let Some(v) = self.cache.get::<GetInfo>("info_extra") {
            return Some(v);
        }
        if self.cache.get::<()>("extra_down").is_some() {
            return None;
        }
        let info = match tokio::time::timeout(
            Duration::from_secs(1),
            self.call_json::<GetInfo>(&ep, "get_info", json!({})),
        )
        .await
        {
            Ok(Ok(info)) if !info.restricted => info,
            _ => {
                self.cache
                    .insert("extra_down", Arc::new(()), 64, Duration::from_secs(10));
                return None;
            }
        };
        let bytes = json_size(&info);
        let arc = Arc::new(info);
        self.cache
            .insert("info_extra", arc.clone(), bytes, Duration::from_secs(10));
        Some(arc)
    }

    pub async fn get_header_by_height(&self, height: u64) -> Result<Arc<BlockHeader>, RpcError> {
        let key = format!("header:h:{height}");
        let _guard = self.flight(&key).lock_owned().await;
        if let Some(v) = self.cache.get::<BlockHeader>(&key) {
            return Ok(v);
        }
        let wrapper: HeaderWrapper = self
            .json_primary("get_block_header_by_height", json!({ "height": height }))
            .await?;
        let bytes = json_size(&wrapper.block_header);
        let arc = Arc::new(wrapper.block_header);
        self.cache
            .insert(&key, arc.clone(), bytes, Duration::from_secs(15));
        Ok(arc)
    }

    pub async fn get_header_by_hash(&self, hash: &str) -> Result<Arc<BlockHeader>, RpcError> {
        let key = format!("header:hash:{hash}");
        let _guard = self.flight(&key).lock_owned().await;
        if let Some(v) = self.cache.get::<BlockHeader>(&key) {
            return Ok(v);
        }
        let wrapper: HeaderWrapper = self
            .json_primary("get_block_header_by_hash", json!({ "hash": hash }))
            .await?;
        let bytes = json_size(&wrapper.block_header);
        let arc = Arc::new(wrapper.block_header);
        self.cache
            .insert(&key, arc.clone(), bytes, Duration::from_secs(15));
        Ok(arc)
    }

    pub async fn get_last_header(&self) -> Result<Arc<BlockHeader>, RpcError> {
        let _guard = self.flight("header:last").lock_owned().await;
        if let Some(v) = self.cache.get::<BlockHeader>("header:last") {
            return Ok(v);
        }
        let wrapper: HeaderWrapper = self
            .json_primary("get_last_block_header", json!({}))
            .await?;
        let bytes = json_size(&wrapper.block_header);
        let arc = Arc::new(wrapper.block_header);
        self.cache
            .insert("header:last", arc.clone(), bytes, Duration::from_secs(5));
        Ok(arc)
    }

    pub async fn get_headers_range(
        &self,
        start: u64,
        end: u64,
    ) -> Result<Arc<Vec<BlockHeader>>, RpcError> {
        if start > end {
            return Ok(Arc::new(vec![]));
        }
        let key = format!("headers:{start}:{end}");
        let _guard = self.flight(&key).lock_owned().await;
        if let Some(v) = self.cache.get::<Vec<BlockHeader>>(&key) {
            return Ok(v);
        }
        let wrapper: HeadersWrapper = self
            .json_primary(
                "get_block_headers_range",
                json!({ "start_height": start, "end_height": end }),
            )
            .await?;
        let bytes = json_size(&wrapper.headers);
        let arc = Arc::new(wrapper.headers);
        self.cache
            .insert(&key, arc.clone(), bytes, Duration::from_secs(20));
        Ok(arc)
    }

    pub async fn get_block(&self, block: BlockRef) -> Result<Arc<GetBlockResult>, RpcError> {
        let key = block.key();
        let _guard = self.flight(&key).lock_owned().await;
        if let Some(v) = self.cache.get::<GetBlockResult>(&key) {
            return Ok(v);
        }
        let result: GetBlockResult = self.json_primary("get_block", block.params()).await?;
        let bytes = json_size(&result);
        let ttl = Duration::from_secs(5);
        let arc = Arc::new(result);
        self.cache.insert(&key, arc.clone(), bytes, ttl);
        Ok(arc)
    }

    pub async fn get_txs(&self, hashes: &[String]) -> Result<Vec<Arc<TxRpc>>, RpcError> {
        if hashes.is_empty() {
            return Ok(vec![]);
        }
        let _guard = self
            .flight(&format!("txs:{}", hashes[0]))
            .lock_owned()
            .await;
        let mut found: HashMap<String, Arc<TxRpc>> = HashMap::new();
        let mut missing: Vec<String> = vec![];
        let mut seen_missing: HashSet<String> = HashSet::new();
        for h in hashes {
            let lower = h.to_ascii_lowercase();
            if found.contains_key(&lower) {
                continue;
            }
            if let Some(tx) = self.cache.get::<TxRpc>(&format!("txrpc:{lower}")) {
                found.insert(lower, tx);
            } else if seen_missing.insert(lower.clone()) {
                missing.push(lower);
            }
        }

        for chunk in missing.chunks(TX_CHUNK) {
            let result: GetTransactionsResult = self
                .http_primary(
                    "/get_transactions",
                    json!({ "txs_hashes": chunk, "decode_as_json": false }),
                )
                .await?;
            for mut tx in result.txs {
                tx.received_timestamp = tx.received_timestamp.filter(|t| *t > 0);
                if tx.as_hex.is_empty() && !tx.prunable_as_hex.is_empty() {
                    tx.as_hex = std::mem::take(&mut tx.pruned_as_hex);
                    tx.as_hex.push_str(&std::mem::take(&mut tx.prunable_as_hex));
                }
                let h = if tx.tx_hash.is_empty() {
                    continue;
                } else {
                    tx.tx_hash.to_ascii_lowercase()
                };
                let ttl = Duration::from_secs(5);
                let bytes = tx.as_hex.len() + tx.pruned_as_hex.len() + tx.as_json.len() + 512;
                let arc = Arc::new(tx);
                self.cache
                    .insert(&format!("txrpc:{h}"), arc.clone(), bytes, ttl);
                found.insert(h, arc);
            }
        }

        let mut out = vec![];
        for h in hashes {
            if let Some(tx) = found.get(&h.to_ascii_lowercase()) {
                out.push(tx.clone());
            }
        }
        Ok(out)
    }

    pub async fn get_tx(&self, hash: &str) -> Result<Arc<TxRpc>, RpcError> {
        let lower = hash.to_ascii_lowercase();
        let txs = self.get_txs(std::slice::from_ref(&lower)).await?;
        txs.into_iter().next().ok_or(RpcError::NotFound)
    }

    pub async fn get_pool_stats(&self) -> Result<Arc<PoolStats>, RpcError> {
        let _guard = self.flight("pool:stats").lock_owned().await;
        if let Some(v) = self.cache.get::<PoolStats>("pool:stats") {
            return Ok(v);
        }
        let wrapper: PoolStatsWrapper = self
            .http_primary("/get_transaction_pool_stats", json!({}))
            .await?;
        let bytes = json_size(&wrapper.pool_stats);
        let arc = Arc::new(wrapper.pool_stats);
        self.cache
            .insert("pool:stats", arc.clone(), bytes, Duration::from_secs(5));
        Ok(arc)
    }

    pub async fn get_pool_hashes(&self) -> Result<Arc<Vec<String>>, RpcError> {
        let _guard = self.flight("pool:hashes").lock_owned().await;
        if let Some(v) = self.cache.get::<Vec<String>>("pool:hashes") {
            return Ok(v);
        }
        let wrapper: PoolHashesWrapper = self
            .http_primary("/get_transaction_pool_hashes", json!({}))
            .await?;
        let hashes: Vec<String> = wrapper
            .tx_hashes
            .into_iter()
            .map(|h| h.to_ascii_lowercase())
            .collect();
        let bytes = hashes.len() * 72 + 128;
        let arc = Arc::new(hashes);
        self.cache
            .insert("pool:hashes", arc.clone(), bytes, Duration::from_secs(5));
        Ok(arc)
    }

    pub async fn get_fee_estimate(&self) -> Result<Arc<FeeEstimate>, RpcError> {
        let _guard = self.flight("fee").lock_owned().await;
        if let Some(v) = self.cache.get::<FeeEstimate>("fee") {
            return Ok(v);
        }
        let fee: FeeEstimate = self.json_primary("get_fee_estimate", json!({})).await?;
        let bytes = json_size(&fee);
        let arc = Arc::new(fee);
        self.cache
            .insert("fee", arc.clone(), bytes, Duration::from_secs(15));
        Ok(arc)
    }

    pub async fn get_outs(
        self: &Arc<Self>,
        tx_hash: &str,
        indices: &[OutputId],
    ) -> Result<Arc<HashMap<OutputId, OutInfo>>, RpcError> {
        let key = format!("outs:{tx_hash}");
        let _guard = self.flight(&key).lock_owned().await;
        if let Some(map) = self.cache.get::<HashMap<OutputId, OutInfo>>(&key) {
            return Ok(map);
        }
        let mut tasks = tokio::task::JoinSet::new();
        for chunk in indices.chunks(OUTS_CHUNK) {
            let rpc = self.clone();
            let ids = chunk.to_vec();
            tasks.spawn(async move {
                let outputs: Vec<_> = ids
                    .iter()
                    .map(|(amount, index)| json!({ "amount": amount, "index": index }))
                    .collect();
                let wrapper: OutsWrapper = rpc
                    .http_primary("/get_outs", json!({ "outputs": outputs, "get_txid": true }))
                    .await?;
                if wrapper.outs.len() != ids.len() {
                    return Err(RpcError::InvalidData);
                }
                Ok(ids.into_iter().zip(wrapper.outs))
            });
        }
        let mut map = HashMap::new();
        while let Some(result) = tasks.join_next().await {
            map.extend(result.map_err(|_| RpcError::InvalidData)??);
        }
        let map = Arc::new(map);
        self.cache.insert(
            &key,
            map.clone(),
            map.len() * 384 + 256,
            Duration::from_secs(5),
        );
        Ok(map)
    }

    pub async fn get_alt_header_by_hash(&self, hash: &str) -> Result<Arc<BlockHeader>, RpcError> {
        let key = format!("altheader:hash:{hash}");
        let _guard = self.flight(&key).lock_owned().await;
        if let Some(v) = self.cache.get::<BlockHeader>(&key) {
            return Ok(v);
        }
        let ep = self.extra_endpoint().ok_or(RpcError::Unsupported)?;
        let wrapper: HeaderWrapper = self
            .call_json(&ep, "get_block_header_by_hash", json!({ "hash": hash }))
            .await?;
        let bytes = json_size(&wrapper.block_header);
        let arc = Arc::new(wrapper.block_header);
        self.cache
            .insert(&key, arc.clone(), bytes, Duration::from_secs(15));
        Ok(arc)
    }

    pub async fn get_alt_blocks_hashes(&self) -> Result<Arc<Vec<String>>, RpcError> {
        let _guard = self.flight("altblocks").lock_owned().await;
        if let Some(v) = self.cache.get::<Vec<String>>("altblocks") {
            return Ok(v);
        }
        let ep = self.extra_endpoint().ok_or(RpcError::Unsupported)?;
        let result: AltBlocksResult = self
            .call_http(&ep, "/get_alt_blocks_hashes", json!({}))
            .await?;
        let blks: Vec<String> = result
            .blks_hashes
            .into_iter()
            .map(|h| h.to_ascii_lowercase())
            .collect();
        let bytes = blks.len() * 72 + 128;
        let arc = Arc::new(blks);
        self.cache
            .insert("altblocks", arc.clone(), bytes, Duration::from_secs(15));
        Ok(arc)
    }

    pub async fn probe_extra(&self) -> bool {
        if !self.extra_configured() {
            return false;
        }
        self.get_info_extra().await.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_errors_are_method_specific() {
        let err = |code, message: &str| RpcErrorObj {
            code,
            message: message.into(),
        };
        let missing = "Internal error: can't get block by hash. Hash = abc.";
        assert!(matches!(
            classify_error("get_block_header_by_hash", err(-5, missing)),
            RpcError::NotFound
        ));
        assert!(matches!(
            classify_error("get_info", err(-5, "can't get info")),
            RpcError::Daemon { .. }
        ));
        assert!(matches!(
            classify_error("get_block", err(-2, "height too large")),
            RpcError::NotFound
        ));
        for code in [-11, -19, -32601] {
            assert!(matches!(
                classify_error("get_info", err(code, "")),
                RpcError::Unsupported
            ));
        }
        assert!(matches!(
            check_status(&json!({"status":"BUSY"})),
            Err(RpcError::Busy)
        ));
    }
}
