use std::env;
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
pub enum RpcAuth {
    Anonymous,
    Digest { user: String, password: String },
    Basic { user: String, password: String },
}

impl RpcAuth {
    pub fn parse(
        mode: &str,
        user: Option<String>,
        password: Option<String>,
    ) -> Result<Self, String> {
        let mode = mode.to_ascii_lowercase();
        if !matches!(mode.as_str(), "digest" | "basic") {
            return Err("MONEROD_RPC_AUTH must be digest or basic".into());
        }
        match (user, password.filter(|p| !p.is_empty())) {
            (None, None) => Ok(Self::Anonymous),
            (Some(user), Some(password)) if mode == "basic" => Ok(Self::Basic { user, password }),
            (Some(user), Some(password)) => Ok(Self::Digest { user, password }),
            _ => Err("set both MONEROD_RPC_USER and MONEROD_RPC_PASSWORD".into()),
        }
    }
}

#[derive(Clone)]
pub struct EndpointConfig {
    pub url: String,
}

#[derive(Clone)]
pub struct Config {
    pub auth: RpcAuth,
    pub bind: String,
    pub restricted: Option<EndpointConfig>,
    pub unrestricted: Option<EndpointConfig>,
    pub fallbacks: Vec<EndpointConfig>,
    pub base_url: Option<String>,
    pub proxy: Option<String>,
    pub cache_bytes: usize,
    pub disable_tools: bool,
    pub public_mode: bool,
    pub hide_mempool_times: bool,
    pub max_concurrency: usize,
    pub max_rpc_inflight: usize,
    pub rpc_timeout: Duration,
    pub request_timeout: Duration,
    pub max_body_bytes: usize,
    pub max_raw_tx_body_bytes: usize,
}

fn env_opt(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn env_usize(name: &str, default: usize) -> Result<usize, String> {
    match env_opt(name) {
        None => Ok(default),
        Some(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| format!("{name} must be a positive integer")),
    }
}

fn env_bool(name: &str) -> bool {
    matches!(
        env_opt(name).map(|v| v.to_ascii_lowercase()).as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

fn tools_disabled(public: bool, value: Option<&str>) -> Result<bool, String> {
    match value.map(str::to_ascii_lowercase).as_deref() {
        None => Ok(public),
        Some("1" | "true" | "yes" | "on") => Ok(true),
        Some("0" | "false" | "no" | "off") => Ok(false),
        _ => Err("MONERO_PRISM_DISABLE_TOOLS must be true or false".into()),
    }
}

fn normalize_url(raw: &str) -> Result<String, String> {
    let mut url = raw.trim().trim_end_matches('/').to_string();
    if url.is_empty() {
        return Err("empty RPC URL".into());
    }
    if !url.contains("://") {
        url = format!("http://{url}");
    }
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("RPC URL must be http:// or https://".into());
    }
    let parsed = reqwest::Url::parse(&url).map_err(|_| "invalid RPC URL")?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(
            "use MONEROD_RPC_USER and MONEROD_RPC_PASSWORD instead of URL credentials".into(),
        );
    }
    Ok(url)
}

/// Remove any userinfo from a URL before it can appear in a startup log line.
pub fn sanitize_url(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://")
        && let Some((_creds, host)) = rest.rsplit_once('@')
    {
        return format!("{scheme}://{host}");
    }
    url.to_string()
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let bind = env_opt("MONERO_PRISM_BIND").unwrap_or_else(|| "127.0.0.1:8082".to_string());
        if bind.parse::<std::net::SocketAddr>().is_err() {
            return Err(
                "MONERO_PRISM_BIND must be an ip:port address, for example 127.0.0.1:8082".into(),
            );
        }

        let restricted_raw =
            env_opt("MONEROD_RESTRICTED_URL").or_else(|| env_opt("MONEROD_RPC_URL"));
        let unrestricted_raw = env_opt("MONEROD_UNRESTRICTED_URL");
        if restricted_raw.is_none() && unrestricted_raw.is_none() {
            return Err("set MONEROD_RESTRICTED_URL or MONEROD_UNRESTRICTED_URL".into());
        }

        let auth = RpcAuth::parse(
            env_opt("MONEROD_RPC_AUTH").as_deref().unwrap_or("digest"),
            env_opt("MONEROD_RPC_USER"),
            env::var("MONEROD_RPC_PASSWORD").ok(),
        )?;

        let endpoint = |raw: String| normalize_url(&raw).map(|url| EndpointConfig { url });
        let restricted = restricted_raw.map(endpoint).transpose()?;
        let unrestricted = unrestricted_raw.map(endpoint).transpose()?;
        let fallbacks = env_opt("MONEROD_FALLBACK_URLS")
            .into_iter()
            .flat_map(|urls| urls.split(',').map(str::to_owned).collect::<Vec<_>>())
            .map(endpoint)
            .collect::<Result<Vec<_>, _>>()?;
        if fallbacks.len() > 3 {
            return Err("Configure at most three MONEROD_FALLBACK_URLS".into());
        }
        let base_url = env_opt("MONERO_PRISM_BASE_URL")
            .map(|v| normalize_url(&v))
            .transpose()?;
        if base_url
            .as_ref()
            .is_some_and(|url| url.contains(['?', '#']) || url.len() > 512)
        {
            return Err(
                "MONERO_PRISM_BASE_URL must be a short HTTP(S) URL without a query or fragment"
                    .into(),
            );
        }

        let proxy = env_opt("MONEROD_PROXY");
        if let Some(p) = &proxy {
            let lower = p.to_ascii_lowercase();
            if !(lower.starts_with("socks5://")
                || lower.starts_with("socks5h://")
                || lower.starts_with("http://")
                || lower.starts_with("https://"))
            {
                return Err(
                    "MONEROD_PROXY must start with socks5://, socks5h://, http:// or https://"
                        .into(),
                );
            }
        }

        let cache_mib = env_usize("MONERO_PRISM_CACHE_MIB", 128)?;
        let max_concurrency = env_usize("MONERO_PRISM_MAX_CONCURRENCY", 64)?;
        if max_concurrency > tokio::sync::Semaphore::MAX_PERMITS {
            return Err("MONERO_PRISM_MAX_CONCURRENCY is too large".into());
        }
        let max_rpc_inflight = env_usize("MONERO_PRISM_MAX_RPC_INFLIGHT", 8)?.clamp(1, 256);
        let rpc_timeout_secs = env_usize("MONERO_PRISM_RPC_TIMEOUT_SECS", 20)?.clamp(1, 300);
        let request_timeout_secs =
            env_usize("MONERO_PRISM_REQUEST_TIMEOUT_SECS", 25)?.clamp(1, 600);
        let max_body_kib = env_usize("MONERO_PRISM_MAX_BODY_KIB", 16)?.clamp(1, 1024);
        let public_mode = env_bool("MONERO_PRISM_PUBLIC_MODE");
        let hide_mempool_times = public_mode || env_bool("MONERO_PRISM_HIDE_MEMPOOL_TIMES");

        Ok(Config {
            auth,
            bind,
            restricted,
            unrestricted,
            fallbacks,
            base_url,
            proxy,
            cache_bytes: cache_mib
                .checked_mul(1024 * 1024)
                .ok_or("MONERO_PRISM_CACHE_MIB is too large")?,
            disable_tools: tools_disabled(
                public_mode,
                env_opt("MONERO_PRISM_DISABLE_TOOLS").as_deref(),
            )?,
            public_mode,
            hide_mempool_times,
            max_concurrency,
            max_rpc_inflight,
            rpc_timeout: Duration::from_secs(rpc_timeout_secs as u64),
            request_timeout: Duration::from_secs(request_timeout_secs as u64),
            max_body_bytes: max_body_kib * 1024,
            max_raw_tx_body_bytes: 2 * 1024 * 1024,
        })
    }

    pub fn primary_is_unrestricted(&self) -> bool {
        self.restricted.is_none() && self.unrestricted.is_some()
    }

    pub fn primary_endpoint(&self) -> &EndpointConfig {
        self.restricted
            .as_ref()
            .or(self.unrestricted.as_ref())
            .expect("config validated at least one endpoint")
    }

    pub fn unrestricted_endpoint(&self) -> Option<&EndpointConfig> {
        if self.restricted.is_some() {
            self.unrestricted.as_ref()
        } else {
            // Primary itself is the unrestricted endpoint.
            self.unrestricted.as_ref().or(self.restricted.as_ref())
        }
    }
}

#[test]
fn public_tools_require_explicit_opt_in() {
    assert!(tools_disabled(true, None).unwrap());
    assert!(!tools_disabled(true, Some("false")).unwrap());
    assert!(!tools_disabled(false, None).unwrap());
    assert!(tools_disabled(true, Some("typo")).is_err());
}
