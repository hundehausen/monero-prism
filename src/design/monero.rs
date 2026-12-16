use super::{HtmlPage, Node, layout, theme};
use maud::html;

pub fn monero_page(network: Option<Node>, tools_enabled: bool) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                h1 { "Monero basics" }
                p class="lede" {
                    "Monero (XMR) is a digital currency with private payments. Anyone can verify the blockchain. To check how much you received, open your wallet."
                }
            }
        }
        div class="grid-2" {
            div class="stack" {
                section class="panel" id="addresses" {
                    h2 class="panel-title" { "Address types on mainnet" }
                    div class="table-wrap" {
                        table aria-label="Mainnet address formats" {
                            thead { tr { th { "Type" } th class="num" { "Starts with" } th class="num" { "Length" } } }
                            tbody {
                                @for (name, first, length) in [("Standard", 4, 95), ("Subaddress", 8, 95), ("Integrated", 4, 106)] {
                                    tr { td { (name) } td class="num" { (first) } td class="num" { (length) " characters" } }
                                }
                            }
                        }
                    }
                    p { "Your wallet has a primary " strong { "standard address" } ". For everyday payments, generate a fresh " strong { "subaddress" } " for each payer. That way, two people who compare addresses won't see the same one. All payments still arrive in the same wallet." }
                    p { "An " strong { "integrated address" } " includes an 8-byte payment ID so a service can match a deposit to an order or account. If a service gives you one, use the whole address." }
                    p class="muted small" { "The first digit and length help identify the format. Check the full address against the recipient's before sending." }
                }
                section class="panel" id="transactions" {
                    h2 class="panel-title" { "What can I check in Prism?" }
                    p { "Search for a transaction ID (TXID), the 64-character hexadecimal string in your wallet. Prism shows the fee, block height and confirmation count. A TXID alone can't prove who received a payment or how much they received." }
                    h3 { "Why can't I look up an address balance?" }
                    p { "Each payment creates a one-time destination on the blockchain. Your wallet uses its private view key to recognize incoming payments. Ring confidential transactions (RingCT) hide amounts, and ring signatures obscure which previous outputs the sender spent." }
                    h3 { "When is a transaction confirmed?" }
                    p {
                        "A transaction in the " a href=(theme::link("/mempool")) { "mempool" }
                        " is waiting for a miner to include it in a block. That block gives it one confirmation. Each block that follows adds another. Monero targets one block every two minutes, but individual blocks can take more or less time."
                    }
                }
            }
            section class="panel" id="denominations" {
                h2 class="panel-title" { "Denominations" }
                p class="small" { "One XMR equals one trillion piconero. A piconero is the smallest possible amount, also called an atomic unit." }
                div class="table-wrap" {
                    table class="compact" aria-label="Monero denominations in XMR" {
                        thead { tr { th { "Unit" } th class="num" { "XMR" } } }
                        tbody {
                            @for (unit, amount) in [
                                ("piconero", "0.000000000001"),
                                ("nanonero", "0.000000001"),
                                ("micronero", "0.000001"),
                                ("millinero", "0.001"),
                                ("centinero", "0.01"),
                                ("decinero", "0.1"),
                                ("monero", "1"),
                                ("decanero", "10"),
                                ("hectonero", "100"),
                                ("kilonero", "1,000"),
                                ("meganero", "1,000,000"),
                            ] {
                                tr class=[(unit == "monero").then_some("row-match")] {
                                    td { (unit) }
                                    td class="num" { (amount) }
                                }
                            }
                        }
                    }
                }
                p class="small" {
                    "For example, a " a href=(theme::link("/fees")) { "fee" }
                    " of 20,000,000 atomic units is 0.00002 XMR, or 20 micronero."
                }
            }
        }
        p class="small muted" {
            "Further reading: "
            a href="https://github.com/monero-project/monero-docs/tree/master/docs/en" { "Monero documentation" }
            " · "
            a href="https://www.getmonero.org/resources/moneropedia/denominations.html" { "Moneropedia: denominations" }
        }
    };
    HtmlPage::ok(layout("Monero basics", network, "", tools_enabled, content))
}
