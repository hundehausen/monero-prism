use std::env;
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug)]
pub struct EndpointConfig {
    pub url: String,
    pub user: Option<String>,
    pub pass: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: String,
    pub restricted: Option<EndpointConfig>,
    pub unrestricted: Option<EndpointConfig>,
    pub proxy: Option<String>,
    pub cache_bytes: usize,
    pub disable_tools: bool,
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
        let bind = env_opt("MONERO_PRISM_BIND").unwrap_or_else(|| "127.0.0.1:8081".to_string());
        if bind.parse::<std::net::SocketAddr>().is_err() {
            return Err(
                "MONERO_PRISM_BIND must be an ip:port address, for example 127.0.0.1:8081".into(),
            );
        }

        let restricted_raw =
            env_opt("MONEROD_RESTRICTED_URL").or_else(|| env_opt("MONEROD_RPC_URL"));
        let unrestricted_raw = env_opt("MONEROD_UNRESTRICTED_URL");
        if restricted_raw.is_none() && unrestricted_raw.is_none() {
            return Err("set MONEROD_RESTRICTED_URL or MONEROD_UNRESTRICTED_URL".into());
        }

        let user = env_opt("MONEROD_RPC_USER");
        let pass = env::var("MONEROD_RPC_PASSWORD")
            .ok()
            .or_else(|| user.as_ref().map(|_| String::new()));

        let mk = |raw: Option<String>| -> Result<Option<EndpointConfig>, String> {
            match raw {
                None => Ok(None),
                Some(r) => Ok(Some(EndpointConfig {
                    url: normalize_url(&r)?,
                    user: user.clone(),
                    pass: pass.clone(),
                })),
            }
        };

        let restricted = mk(restricted_raw)?;
        let unrestricted = mk(unrestricted_raw)?;
        // If only an unrestricted URL is given it is also the primary endpoint.
        if restricted.is_none() && unrestricted.is_some() {
            // Keep the explicit unrestricted endpoint for extra calls; primary will use it.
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

        Ok(Config {
            bind,
            restricted,
            unrestricted,
            proxy,
            cache_bytes: cache_mib
                .checked_mul(1024 * 1024)
                .ok_or("MONERO_PRISM_CACHE_MIB is too large")?,
            disable_tools: env_bool("MONERO_PRISM_DISABLE_TOOLS"),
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
