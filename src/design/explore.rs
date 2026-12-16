use super::{HtmlPage, Node, ToolError, ToolField, ToolForm, ToolValues, layout, panel, theme};
use crate::{
    config::{Config, EndpointConfig, VERSION},
    crypto,
    rpc::{GetBlockResult, GetInfo},
};
use maud::{Html, html};
use qrcodegen::{QrCode, QrCodeEcc};
use std::fmt::Write;

pub fn share(url: &str, path: &str, node: Option<Node>, tools: bool) -> HtmlPage {
    let content = html! {
        section class="panel share" {
            h1 { "Share link" }
            @if let Ok(code) = QrCode::encode_text(url, QrCodeEcc::Medium) {
                @let size = code.size() + 8;
                @let mut modules = String::new();
                @for y in 0..code.size() {
                    @for x in 0..code.size() {
                        @if code.get_module(x,y) {
                            @let _ = write!(modules,"M{} {}h1v1h-1z",x+4,y+4);
                        }
                    }
                }
                svg viewBox=(format!("0 0 {size} {size}")) role="img" aria-label="QR code for the link below" shape-rendering="crispEdges" {
                    rect width=(size) height=(size) fill="white" {}
                    path d=(modules) fill="black" {}
                }
            }
            a class="mono break" href=(theme::link(path)) { (url) }
        }
    };
    HtmlPage::ok(layout("Share link", node, "", tools, content))
}

pub fn neighbors(block: &GetBlockResult, hash: &str) -> Html {
    let ids: Vec<_> = block
        .miner_tx_hash
        .as_ref()
        .or(block.block_header.miner_tx_hash.as_ref())
        .into_iter()
        .chain(&block.tx_hashes)
        .filter(|h| crate::format::valid_hash(h))
        .collect();
    let Some(i) = ids.iter().position(|h| h.eq_ignore_ascii_case(hash)) else {
        return html! {};
    };
    if ids.len() < 2 {
        return html! {};
    }
    html! {
        nav class="panel-head small neighbors" aria-label="Transactions in this block" {
            @if i > 0 { a href=(theme::link(format!("/tx/{}",ids[i-1]))) { "← Previous transaction" } }
            span class="muted" { (i+1) " of " (ids.len()) " in block #" (block.block_header.height) }
            @if let Some(next) = ids.get(i+1) { a href=(theme::link(format!("/tx/{next}"))) { "Next transaction →" } }
        }
    }
}

fn connection(
    role: &str,
    endpoint: &EndpointConfig,
    info: Option<&GetInfo>,
    inactive: &str,
) -> Html {
    let origin = reqwest::Url::parse(&endpoint.url)
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_default();
    html! {
        li {
            div {
                strong { (role) }
                div class="mono muted" { (origin) }
            }
            @if let Some(i) = info {
                div {
                    (if i.restricted {"Restricted"} else {"Unrestricted"}) " RPC"
                    div class="mono muted" {
                        (crate::chain::network_name(i)) " · #" (super::commas(crate::chain::top_height(i).into()))
                        @if !i.version.is_empty() { " · v" (i.version) }
                    }
                }
                @if i.offline { span class="badge badge-warn" { "Node offline" } }
                @else if !i.synchronized || i.busy_syncing { span class="badge badge-warn" { "Syncing" } }
                @else { span class="sync" { "Connected · synced" } }
            } @else {
                span class="muted small" { (inactive) }
            }
        }
    }
}

pub fn instance(
    node: Option<Node>,
    cfg: &Config,
    info: Option<&GetInfo>,
    extra: Option<&GetInfo>,
) -> HtmlPage {
    let content = html! {
        div class="instance-head" {
            img src="/assets/icon.svg" width="104" height="104" alt="";
            div {
                h1 { "Monero Prism" }
                p class="mono muted" { "v" (VERSION) " · " (if cfg.public_mode { "Public mode" } else { "Private mode" }) }
            }
            a class="btn" href="https://github.com/hundehausen/monero-prism" { "View on GitHub ↗" }
        }
        @if !cfg.public_mode {
            (panel("Node connections", html! {
                ul class="connections" {
                    @if let Some(primary) = cfg.restricted.as_ref().or(cfg.unrestricted.as_ref()) {
                        (connection("Primary", primary, info.filter(|i| i.source_index == 0),
                            if info.is_some() { "Using fallback" } else { "Unavailable" }))
                    }
                    @for (index, endpoint) in cfg.fallbacks.iter().enumerate() {
                        (connection(&format!("Fallback {}", index+1), endpoint,
                            info.filter(|i| i.source_index == index+1), "Not in use"))
                    }
                    @if let Some(endpoint) = cfg.unrestricted.as_ref().filter(|_| cfg.restricted.is_some()) {
                        (connection("Extra RPC", endpoint, extra, "Unrestricted RPC unavailable"))
                    }
                }
            }))
        }
        div class="charts" {
            (panel("Privacy", html! {
                p { "Prism uses no JavaScript, cookies or third-party assets. It keeps no access logs. This server and any reverse proxy can see your IP address and requests. Proxies may log them." }
                p { "Search keeps queries out of the URL. Nodes still see lookups, and your browser may save form history. Permalinks include the block hash or transaction ID." }
                @if !cfg.disable_tools {
                    p { "This server receives addresses, keys and raw transactions but does not store them. It sends key images to the node." }
                }
            }))
            (panel("This instance", html! {
                dl class="kv kv-wide" {
                    dt { "Network" } dd { (node.as_ref().map_or("Unavailable",|n| n.name.as_str())) }
                    dt { "Verification tools" } dd {
                        @if cfg.disable_tools { "Disabled" }
                        @else { a href=(theme::link("/tools")) { "Enabled" } }
                    }
                    dt { "Mempool times" } dd { (if cfg.hide_mempool_times { "Hidden" } else { "Shown when available" }) }
                    dt { "Read-only API" } dd { a href=(theme::link("/api")) { "Documentation" } }
                }
            }))
        }
    };
    HtmlPage::ok(layout(
        "Privacy & instance",
        node,
        "",
        !cfg.disable_tools,
        content,
    ))
}

pub fn glossary() -> Html {
    html! {
        details class="panel" id="glossary" {
            summary { "How to read a Monero transaction" }
            dl class="kv kv-wide" {
                dt { "RingCT" } dd { "Hides the amounts transferred while allowing nodes to check that the transaction balances." }
                dt { "Key image" } dd { "A unique mark for a spent output. Nodes reject a second spend with the same mark without learning which ring member it represents." }
                dt { "Stealth address" } dd { "A one-time destination derived from a recipient's address. The output key is public, but the recipient's wallet address is not." }
                dt { "View tag" } dd { "A short hint that lets a wallet skip most unrelated outputs while scanning. A tag match alone does not establish ownership." }
            }
        }
    }
}

pub fn inspectors(values: &ToolValues, error: Option<&ToolError>) -> Html {
    let address_error = error.and_then(|e| e.field_message(ToolField::AddressInput));
    let address_form_error = error.and_then(|e| e.form_message(ToolForm::Address));
    let key_image_error = error.and_then(|e| e.field_message(ToolField::KeyImage));
    let key_image_form_error = error.and_then(|e| e.form_message(ToolForm::KeyImage));
    html! {
        div class="charts" {
            @for (path,name,title,help) in [
                ("address","address","Inspect address","Check the network, address type and checksum."),
                ("key-image","key_image","Check key image","The node checks the blockchain and mempool for this key image.")
            ] {
                @let is_address = path == "address";
                @let field_error = if is_address { address_error } else { key_image_error };
                @let form_error = if is_address { address_form_error } else { key_image_form_error };
                @let value = if is_address { &values.address } else { &values.key_image };
                @let input_id = if is_address { "tool-address" } else { "tool-key-image" };
                @let error_id = if is_address { "tool-address-error" } else { "tool-key-image-error" };
                section class="panel" {
                    h2 { (if is_address { "Monero address" } else { "Key image" }) }
                    p class="small muted" { (help) }
                    form class="tool-form" method="post" action=(theme::link(format!("/tools/{path}"))) autocomplete="off" {
                        @if let Some(message) = form_error {
                            p class="notice warn" role="alert" tabindex="-1" autofocus { (message) }
                        }
                        input id=(input_id) type="text" name=(name) value=(value) aria-label=(title) required spellcheck="false" maxlength="106"
                            placeholder=(if is_address { "Standard, integrated or subaddress" } else { "64 hex characters" })
                            autofocus[field_error.is_some()]
                            aria-invalid=[field_error.map(|_| "true")]
                            aria-describedby=[field_error.map(|_| error_id)];
                        @if let Some(message) = field_error {
                            p id=(error_id) class="field-error" role="alert" { (message) }
                        }
                        button type="submit" { (title) }
                    }
                }
            }
        }
    }
}

pub fn address(addr: &monero::Address, node: Option<Node>) -> HtmlPage {
    let network = crypto::network_label(addr.network);
    let content = html! {
        div class="page-head" { h1 { "Valid Monero address" } }
        @if node.as_ref().is_some_and(|n| n.name != network) {
            p class="notice warn" { "This address belongs to a different network than the explorer." }
        }
        (panel("Address details", html! {
            dl class="kv kv-wide" {
                dt { "Network" } dd { (network) }
                dt { "Type" } dd { (crypto::address_type_label(addr.addr_type)) }
                dt { "Checksum" } dd { "Valid" }
                @if let monero::util::address::AddressType::Integrated(id) = addr.addr_type {
                    dt { "Payment ID" } dd class="mono break" title="Click to select" { (hex::encode(&id[..])) }
                }
                dt { "Public spend key" } dd class="mono break" title="Click to select" { (hex::encode(addr.public_spend.as_bytes())) }
                dt { "Public view key" } dd class="mono break" title="Click to select" { (hex::encode(addr.public_view.as_bytes())) }
            }
        }))
        a href=(theme::link("/tools")) { "← Tools" }
    };
    HtmlPage::ok(layout("Address details", node, "tools", true, content))
}

pub fn image(image: &str, status: u8, node: Option<Node>) -> HtmlPage {
    let content = html! {
        div class="page-head" { h1 { "Key image status" } }
        (panel(match status { 1 => "Spent on chain", 2 => "Spend pending in the mempool", _ => "No spend reported by this node" },html!{
            p class="mono break" title="Click to select" { (image) }
            p class="muted small" { "This check cannot establish ownership or prove that an output exists." }
        }))
        a href=(theme::link("/tools")) { "← Tools" }
    };
    HtmlPage::ok(layout("Key image status", node, "tools", true, content))
}
