use axum::extract::Request;
use axum::http::Method;
use maud::{Html, html};

tokio::task_local! {
    static PAGE: Page;
}

pub struct Page {
    mode: &'static str,
    params: Option<String>,
}

impl Page {
    pub fn from_request(req: &Request) -> Self {
        let query = req.uri().query().unwrap_or_default();
        let mode = query
            .split('&')
            .find_map(|p| match p {
                "theme=light" => Some("light"),
                "theme=dark" => Some("dark"),
                _ => None,
            })
            .unwrap_or("auto");
        // Keep the current window, filters and live mode when switching themes.
        let params = (req.method() == Method::GET).then(|| {
            query
                .split('&')
                .filter(|p| {
                    let Some((key, _)) = p.split_once('=') else {
                        return false;
                    };
                    match key {
                        "q" => req.uri().path() == "/mempool",
                        "blocks" | "end" | "live" | "weight" | "hashrate" | "page" | "sort"
                        | "order" | "tx" => true,
                        _ => false,
                    }
                })
                .collect::<Vec<_>>()
                .join("&")
        });
        Self { mode, params }
    }

    pub async fn render<T>(self, response: impl Future<Output = T>) -> T {
        PAGE.scope(self, response).await
    }
}

pub fn mode() -> &'static str {
    PAGE.try_with(|p| p.mode).unwrap_or("auto")
}

fn with_mode(mut path: String, mode: &str) -> String {
    if mode != "auto" {
        let index = path.find('#').unwrap_or(path.len());
        let separator = if path[..index].contains('?') {
            '&'
        } else {
            '?'
        };
        path.insert_str(index, &format!("{separator}theme={mode}"));
    }
    path
}

pub fn link(path: impl Into<String>) -> String {
    with_mode(path.into(), mode())
}

// GET form submission replaces the action's query string.
pub fn field() -> Html {
    html! {
        @if mode() != "auto" {
            input type="hidden" name="theme" value=(mode());
        }
    }
}

pub fn controls(search: Option<&str>) -> Html {
    let params = PAGE.try_with(|p| p.params.clone()).unwrap_or_default();
    let options = [("auto", "Auto"), ("light", "Light"), ("dark", "Dark")];
    html! {
        @if let Some(id) = search {
            form class="theme" method="post" action="/search" aria-label="Theme" {
                input type="hidden" name="q" value=(id);
                @for (value,label) in options {
                    button type="submit" formaction=(with_mode("/search".into(),value)) aria-pressed=(value == mode()) { (label) }
                }
            }
        } @else if let Some(params) = params {
            nav class="theme" aria-label="Theme" {
                @for (value,label) in options {
                    @let query = if params.is_empty() { String::new() } else { format!("?{params}") };
                    @let href = with_mode(query,value);
                    a href=(if href.is_empty() { "?" } else { &href }) aria-current=[(value == mode()).then_some("true")] { (label) }
                }
            }
        }
    }
}
