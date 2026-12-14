use crate::cache::Cache;
use crate::config::Config;
use crate::rpc::Rpc;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub cache: Arc<Cache>,
    pub rpc: Arc<Rpc>,
    pub limit: Arc<Semaphore>,
}

impl AppState {
    pub fn new(cfg: Config) -> Result<AppState, String> {
        let cache = Arc::new(Cache::new(cfg.cache_bytes));
        let rpc = Arc::new(Rpc::new(&cfg, cache.clone())?);
        let limit = Arc::new(Semaphore::new(cfg.max_concurrency));
        Ok(AppState {
            cfg: Arc::new(cfg),
            cache,
            rpc,
            limit,
        })
    }
}
