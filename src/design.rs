mod api;
mod blocks;
pub mod charts;
pub mod explore;
pub mod fees;
mod mempool;
pub mod network;
mod rings;
pub mod theme;
mod tools;
mod tracking;
mod transaction;

pub use api::api_docs_page;
pub use blocks::{altblocks_page, block_page, home_page};
pub use mempool::mempool_page;
pub use tools::{
    ToolError, ToolField, ToolForm, ToolValues, decode_result_page, prove_result_page,
    raw_tx_result_page, tools_error_page, tools_page,
};
pub use transaction::tx_page;

use crate::config::VERSION;
use crate::format::{commas, short_hash};
use crate::views::*;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use maud::{DOCTYPE, Html, html};

pub struct HtmlPage {
    pub status: StatusCode,
    pub body: String,
    pub cache: &'static str,
    refresh_seconds: Option<u16>,
}

impl HtmlPage {
    pub fn ok(markup: Html) -> HtmlPage {
        Self::status(StatusCode::OK, markup)
    }

    fn with_refresh(mut self, seconds: Option<u16>) -> Self {
        self.refresh_seconds = seconds;
        self
    }
    pub fn status(status: StatusCode, markup: Html) -> HtmlPage {
        HtmlPage {
            status,
            body: markup.into_string(),
            cache: "no-store",
            refresh_seconds: None,
        }
    }
}

impl IntoResponse for HtmlPage {
    fn into_response(self) -> Response {
        let mut resp = (
            self.status,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            self.body,
        )
            .into_response();
        if let Ok(v) = HeaderValue::from_str(self.cache) {
            resp.headers_mut().insert(header::CACHE_CONTROL, v);
        }
        if let Some(seconds) = self.refresh_seconds {
            resp.headers_mut()
                .insert("refresh", HeaderValue::from(seconds));
        }
        resp
    }
}

fn nav_class(active: bool) -> &'static str {
    if active {
        "nav-link active"
    } else {
        "nav-link"
    }
}

#[derive(Clone)]
pub struct Node {
    pub name: String,
    pub restricted: bool,
    pub extra: bool,
    pub offline: bool,
    pub synced: bool,
    pub public_mode: bool,
    pub degraded: bool,
}

impl From<&NetworkView> for Node {
    fn from(net: &NetworkView) -> Self {
        Self {
            name: net.network.clone(),
            restricted: net.restricted.unwrap_or(false),
            extra: net.unrestricted_available.unwrap_or(false),
            offline: net.offline.unwrap_or(false),
            synced: net.synchronized.unwrap_or(false),
            public_mode: net.public_mode,
            degraded: net.service_degraded,
        }
    }
}

fn layout(
    title: &str,
    network: Option<Node>,
    active: &str,
    tools_enabled: bool,
    content: Html,
) -> Html {
    layout_with_search(title, network, active, tools_enabled, content, None)
}

fn layout_with_search(
    title: &str,
    network: Option<Node>,
    active: &str,
    tools_enabled: bool,
    content: Html,
    search: Option<&str>,
) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" data-theme=(theme::mode()) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                meta name="referrer" content="no-referrer";
                meta name="description" content="A minimal, zero-JavaScript, privacy-first Monero block explorer.";
                title { (title) " · monero-prism" }
                link rel="icon" href="/assets/icon.svg" type="image/svg+xml";
                link rel="stylesheet" href="/static/style.css?v=10";
            }
            body {
                a class="skip" href="#main" { "Skip to content" }
                header class="site-header" {
                    div class="header-inner" {
                        div class="brand-row" {
                            a class="brand" href=(theme::link("/")) {
                                img class="brand-mark" src="/assets/icon.svg" alt="" width="24" height="24";
                                span class="brand-name" { "monero-prism" }
                            }
                            @if let Some(net) = &network {
                                span class="badge" { (net.name) }
                            }
                        }
                        nav class="nav" aria-label="Primary" {
                            a class=(nav_class(active == "home")) aria-current=[(active == "home").then_some("page")] href=(theme::link("/")) { "Blocks" }
                            a class=(nav_class(active == "mempool")) aria-current=[(active == "mempool").then_some("page")] href=(theme::link("/mempool")) { "Mempool" }
                            a class=(nav_class(active == "charts")) aria-current=[(active == "charts").then_some("page")] href=(theme::link("/charts")) { "Charts" }
                            a class=(nav_class(active == "stats")) aria-current=[(active == "stats").then_some("page")] href=(theme::link("/stats")) { "Network" }
                            a class=(nav_class(active == "fees")) aria-current=[(active == "fees").then_some("page")] href=(theme::link("/fees")) { "Fees" }
                            @if network.as_ref().is_some_and(|n| n.extra) {
                                a class=(nav_class(active == "altblocks")) aria-current=[(active == "altblocks").then_some("page")] href=(theme::link("/altblocks")) { "Alt blocks" }
                            }
                            @if tools_enabled {
                                a class=(nav_class(active == "tools")) aria-current=[(active == "tools").then_some("page")] href=(theme::link("/tools")) { "Tools" }
                            }
                            a class=(nav_class(active == "api")) aria-current=[(active == "api").then_some("page")] href=(theme::link("/api")) { "API" }
                        }
                    }
                    div class="search-row" {
                        form class="search" method="post" action=(theme::link("/search")) role="search" {
                            input type="search" name="q" value=[search] placeholder="TXID, height, hash or date" title="Search by transaction ID (TXID), block height, block hash or UTC date (YYYY-MM-DD)" autocomplete="off" spellcheck="false" required aria-label="Search by transaction ID (TXID), block height, block hash or UTC date";
                            button type="submit" { "Search" }
                        }
                    }
                }
                main id="main" class="container" {
                    @if let Some(n) = &network {
                        @if n.public_mode {
                            @if n.degraded {
                                p class="notice warn" { "The explorer is temporarily unavailable or catching up. Recent data may be missing." }
                            }
                        } @else if n.offline {
                            p class="notice warn" { "Node offline. Blocks and confirmations may be out of date." }
                        } @else if !n.synced {
                            p class="notice warn" { "Node syncing. Recent blocks and transactions may be missing. " a href="/health" { "Check status" } }
                        }
                    }
                    (content)
                }
                footer class="site-footer" {
                    div class="footer-inner" {
                        span { "monero-prism v" (VERSION)
                            @if !network.as_ref().is_some_and(|n| n.public_mode) {
                                @if let Some(n) = &network {
                                    " · " (match (n.restricted,n.extra) {
                                        (true,true) => "Restricted + unrestricted RPC",
                                        (true,false) => "Restricted RPC",
                                        _ => "Unrestricted RPC",
                                    })
                                }
                            }
                        }
                        (theme::controls(search))
                        span class="footer-links" {
                            a href=(theme::link("/instance")) { "Privacy & instance" }
                            " · "
                            a href=(theme::link("/api")) { "API" }
                            " · "
                            a href="/health" { "Health" }
                            " · "
                            a href="https://github.com/hundehausen/monero-prism" { "Source" }
                        }
                    }
                }
            }
        }
    }
}

fn stat(label: &str, value: &str, sub: Option<&str>) -> Html {
    html! {
        div class="stat" {
            span class="stat-label" { (label) }
            span class="stat-value" { (value) }
            @if let Some(s) = sub {
                span class="stat-sub" { (s) }
            }
        }
    }
}

fn panel(title: &str, body: Html) -> Html {
    html! {
        section class="panel" {
            h2 class="panel-title" { (title) }
            (body)
        }
    }
}

fn refresh_controls(interval: Option<u16>, toggle_url: &str) -> Html {
    html! {
        div class="refresh" {
            span { "Updated " (crate::format::format_utc(crate::format::now_unix())) }
            a class="btn btn-ghost" href="" { "↻ Refresh" }
            @if !toggle_url.is_empty() {
                a class="btn btn-ghost" href=(theme::link(toggle_url)) {
                    @if let Some(seconds) = interval {
                        "Pause (" (seconds) "s)"
                    } @else {
                        "Auto-refresh"
                    }
                }
            }
        }
    }
}

fn commas_str(decimal: &str) -> String {
    if let Ok(n) = decimal.parse::<u128>() {
        commas(n)
    } else {
        decimal.to_string()
    }
}

fn key_notice() -> Html {
    html! {
        p class="notice warn" {
            strong { "This server receives your address and keys. " }
            "Only use an instance and connection you trust. Prism does not log or store submissions. Never enter a seed phrase or private spend key."
        }
    }
}

pub fn error_page(
    status: StatusCode,
    title: &str,
    message: &str,
    network: Option<Node>,
    tools_enabled: bool,
) -> HtmlPage {
    let content = html! {
        section class="panel error-panel" {
            p class="eyebrow" { (status.as_u16()) }
            h1 { (title) }
            p class="lede" { (message) }
            p { a class="btn btn-ghost" href=(theme::link("/")) { "← Back to blocks" } }
        }
    };
    HtmlPage::status(status, layout(title, network, "", tools_enabled, content))
}

pub enum RecoveryAction {
    Link {
        label: String,
        href: String,
    },
    Post {
        label: String,
        action: String,
        field: String,
        value: String,
    },
}

impl RecoveryAction {
    pub fn link(label: impl Into<String>, href: impl Into<String>) -> Self {
        Self::Link {
            label: label.into(),
            href: href.into(),
        }
    }

    pub fn post(
        label: impl Into<String>,
        action: impl Into<String>,
        field: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        Self::Post {
            label: label.into(),
            action: action.into(),
            field: field.into(),
            value: value.into(),
        }
    }
}

pub struct Recovery<'a> {
    pub status: StatusCode,
    pub title: &'a str,
    pub message: &'a str,
    pub network: Option<Node>,
    pub tools_enabled: bool,
    pub search: Option<&'a str>,
    pub actions: Vec<RecoveryAction>,
    pub tips: bool,
}

pub fn recovery_page(recovery: Recovery<'_>) -> HtmlPage {
    let content = html! {
        section class="panel error-panel" {
            p class="eyebrow" { (recovery.status.as_u16()) }
            h1 { (recovery.title) }
            p class="lede" { (recovery.message) }
            @if let Some(query) = recovery.search {
                form class="search recovery-search" method="post" action=(theme::link("/search")) role="search" {
                    input type="search" name="q" value=(query) placeholder="TXID, height, hash or date" title="Search by transaction ID (TXID), block height, block hash or UTC date (YYYY-MM-DD)" autocomplete="off" spellcheck="false" required aria-label="Search again";
                    button type="submit" { "Search again" }
                }
            }
            @if !recovery.actions.is_empty() {
                div class="recovery-actions" {
                    @for action in &recovery.actions {
                        @match action {
                            RecoveryAction::Link { label, href } => {
                                a class="btn btn-ghost" href=(href) { (label) }
                            }
                            RecoveryAction::Post { label, action, field, value } => {
                                form class="inline-action" method="post" action=(action) {
                                    input type="hidden" name=(field) value=(value);
                                    button class="btn btn-ghost" type="submit" { (label) }
                                }
                            }
                        }
                    }
                }
            }
            @if recovery.tips {
                div class="search-help" {
                    p class="small muted" { "Search accepts:" }
                    ul class="small" {
                        li { strong { "Block height" } " — e.g. " span class="mono" { "3829156" } }
                        li { strong { "Block or transaction hash" } " — 64 hexadecimal characters" }
                        li { strong { "UTC date" } " — e.g. " span class="mono" { "2024-02-29" } " or " span class="mono" { "2024-02-29T12:30:00Z" } }
                    }
                }
            }
        }
    };
    HtmlPage::status(
        recovery.status,
        layout_with_search(
            recovery.title,
            recovery.network,
            "",
            recovery.tools_enabled,
            content,
            recovery.search,
        ),
    )
}
