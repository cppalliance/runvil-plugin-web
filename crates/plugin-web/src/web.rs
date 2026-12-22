//! The crate's Plugin, [`Web`], and the Pack it inserts. [`Web`] is the
//! instance the Host holds while the Plugin is loaded: it owns the fetch
//! client, the search client, and the runtime that every request runs on.
//! [`WebPack`] is one run's instance of the Pack `runvil/web`: it lists
//! the Pack's two tools and performs their calls.
//!
//! Both clients are built once, when the Plugin loads, the fetch client
//! over the default fetch policy. The Plugin is handed no configuration,
//! so nothing a Host or a prompt passes reaches that policy. What a Host
//! does pass is its resources, which every call is lent, and a search
//! reads where it goes from them.

use std::error::Error;

use runvil_client::WebSearchClient;
use runvil_plugin_sdk::{
    BoxFuture, Caller, Pack, PackInfo, Plugin, Refusal, ToolCall, ToolError, ToolErrorKind,
    ToolInfo, ToolOutput,
};
use serde_json::Value;
use tokio::runtime::Runtime;

use crate::config::FetchConfig;
use crate::fetch::{FetchClient, WebFetch};
use crate::search::WebSearch;

/// The Pack's name. Its Pack id is `web`, so a prompt reaches its tools as
/// `web/fetch` and `web/search`.
const PACK_NAME: &str = "runvil/web";

/// The Pack's name and description. Its name is `runvil/web`, so its Pack
/// id is `web`, and a prompt reaches its tools as `web/fetch` and
/// `web/search`.
const INFO: PackInfo = PackInfo::new(PACK_NAME).description("Search the web and fetch pages");

/// The fetch tool's name within the Pack, the last segment of its Lua id.
const FETCH: &str = "fetch";

/// The search tool's name within the Pack, the last segment of its Lua id.
const SEARCH: &str = "search";

/// Prompt-authoring notes for `web/fetch`, served through [`Plugin::tool_help`].
const FETCH_HELP: &str = r#"# Usage

Call from Lua with `tools.call("web/fetch", { url = "https://example.com/" })` or offer to the model with `tools.offer("web/fetch")` (default model wire name: `web_fetch`).

```lua
local page = tools.call("web/fetch", {
  url = "https://example.com/article",
  max_chars = 12000,
  raw = false,
})
```

# Output Format

Returns trusted plain text made of three header lines, a blank line, and the body text:

```text
url: https://example.com/article
truncated: false
extraction: readability

<markdown or verbatim text>
```

- `url:` is the final URL after redirects, cleaned by stripping `#fragment`, default ports (80 and 443), and tracking query parameters while keeping other query parameters. The outbound `GET` sends the caller's original query string unchanged.
- `truncated:` is `true` when the body was cut on a character boundary at 40,000 characters (or `max_chars` when smaller, clamped to 40,000) or when a flat `text/*` response exceeded the 8 MiB body cap.
- `extraction:` names how the body was produced:
  - `readability`: main article extracted from HTML (`text/html`, `application/xhtml+xml`) and rendered to Markdown.
  - `raw-html`: whole HTML document rendered to Markdown (skipping `script` and `style` elements), used when `raw` is `true`, when the extracted article is empty, or when the extracted article is small relative to the page and the whole page fits within `max_chars`. Relative links and image sources resolve to absolute URLs against the page's `<base href>` or cleaned final URL.
  - `plain`: non-HTML text (`text/*`, `application/json`, `application/xml`, and `+json` or `+xml` subtypes) decoded using the declared `Content-Type` charset (defaulting to UTF-8) and returned verbatim. Binary types and responses missing `Content-Type` are refused.

# SSRF Policy and Limits

Enforces a fixed built-in policy on the initial URL and every redirect hop:

- Scheme: `https` only; ports 80 and 443 only; URLs up to 2,000 characters; userinfo (`user:pass@`) is refused.
- Hosts: domain names only (bare IP-literal hosts are refused); every resolved IP is checked at connection time and only public IP addresses are allowed (private, loopback, link-local, and other non-public ranges are dropped without revealing resolved addresses).
- Redirects: at most 5 redirects followed; `https` to `http` downgrades are refused.
- Body and timeouts: 8 MiB decompressed body cap (HTML, JSON, and XML over 8 MiB are refused; flat `text/*` is truncated at 8 MiB); 5 second TCP connect timeout per hop; 20 second total request timeout.
- Requests connect directly without ambient proxies, cookies, automatic `Referer` headers, or default credentials.

# Failures

- Hard failures: invalid arguments, policy-refused URLs (unparseable URL, over 2,000 characters, userinfo, disallowed port, IP-literal host, or a host resolving outside public IP ranges), and unfinished fetch tasks. On `Caller::Script` (`tools.call`), these return a `ToolError`; on `Caller::Model`, the error message is returned as trusted plain text.
- Soft failures: HTTP error statuses, timeouts, network and DNS errors, refused redirects, disallowed schemes (such as `http`), oversized responses, unsupported or missing `Content-Type`, and unknown charsets. These return as trusted plain text for both script and model callers.
"#;

/// Prompt-authoring notes for `web/search`, served through [`Plugin::tool_help`].
const SEARCH_HELP: &str = r#"# Usage

Call from Lua with `tools.call("web/search", { query = "..." })` and decode the returned JSON string with `json.decode`, or offer to the model with `tools.offer("web/search")` (default model wire name: `web_search`).

```lua
local raw = tools.call("web/search", {
  query = "rust async runtime",
  count = 5,
})
local data = json.decode(raw)
for _, item in ipairs(data.results) do
  -- item.title, item.url, item.description
end
```

# Output Format

Returns trusted compact JSON with the normalized query and result list:

```json
{
  "query": "rust async runtime",
  "results": [
    {
      "title": "Tokio",
      "url": "https://tokio.rs/",
      "description": "An asynchronous runtime for Rust.",
      "age": "2 days ago",
      "site_name": "tokio.rs",
      "extra_snippets": ["Additional matching excerpt."]
    }
  ]
}
```

- Every result includes `title`, `url`, and `description`.
- Optional fields `age`, `site_name`, and `extra_snippets` appear when supplied by the backend.
- Parse the returned string with `json.decode` before reading fields in Lua.

# Host Resource and Normalization

- Requires a version 1 `runvil/web-search` entry in the Host's resources targeting either the Runvil Gateway (`url`, optional `api_key`, optional `max_rps`) or direct Brave Web Search (`provider: "brave"`, `api_key`, optional `base_url`, optional `max_rps`).
- All Packs in one Plugin instance share one client, connection pool, and rate limiter (direct Brave defaults to 1.0 request per second; Gateway entries are unpaced by default). Search requests honor system proxy settings.
- Result URLs are cleaned by removing `#fragment`, default ports, and tracking query parameters (such as `utm_*`, `fbclid`, `gclid`, and `srsltid`), deduplicated on identical cleaned URLs, filtered by `include_domains` and `exclude_domains`, and capped at 2 results per host (grouping a www prefix with its bare host).
- Requests enforce a 30 second timeout and response size caps of 256 KiB from the Gateway or 8 MiB from Brave. Unknown arguments are rejected.

# Failures

- On `Caller::Script` (`tools.call`), failures return a `ToolError`: `InvalidArguments` for schema and bound checks (run before reading Host resources) or backend-specific argument errors; `Transport` when `runvil/web-search` is absent or the request fails or times out; `Backend` for non-success upstream responses or invalid replies; and `Other` for non-version-1 resource entries or unfinished search tasks.
- On `Caller::Model`, every `ToolError` is returned as trusted plain text holding the error message.
- Configured API keys are redacted from upstream error bodies and excluded from outputs and diagnostics.
"#;

/// The Plugin instance the Host holds while the Plugin is loaded. It
/// holds what every run shares: the two clients and the runtime that runs
/// every request. Nothing outlives the instance.
#[derive(Debug)]
pub struct Web {
    /// The hardened client every fetch goes through, built once, so every
    /// run shares one connection pool.
    fetch: FetchClient,
    /// The client every search goes through, built once, so every run
    /// shares its connection pools and its rate limiter.
    search: WebSearchClient,
    /// Runs every request, fetch and search alike: a call spawns its
    /// work here and awaits the task. Two worker threads, with I/O and
    /// time on. Dropping the instance drops it, which joins its threads,
    /// so an unload leaves no thread behind.
    requests: Runtime,
}

impl Web {
    /// The instance whose fetch tool enforces `policy`. [`Plugin::load`]
    /// passes the default policy, and only the crate's tests pass
    /// another.
    ///
    /// # Errors
    /// Returns a [`Refusal`] when the fetch client or the search client
    /// cannot be built, which happens when the TLS backend fails to
    /// start, and when the system will not start a thread of the runtime.
    fn with_fetch_config(policy: FetchConfig) -> Result<Web, Refusal> {
        let fetch = FetchClient::try_with_config(policy).map_err(|error| {
            Refusal::new(format!(
                "web could not build its fetch client: {}",
                chain(&error)
            ))
        })?;
        let search = WebSearchClient::try_new().map_err(|error| {
            Refusal::new(format!(
                "web could not build its search client: {}",
                chain(&error)
            ))
        })?;
        let requests = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("plugin-web-requests")
            .enable_io()
            .enable_time()
            .build()
            .map_err(|error| {
                Refusal::new(format!(
                    "web could not start the threads that run its requests: {error}"
                ))
            })?;
        Ok(Web {
            fetch,
            search,
            requests,
        })
    }
}

impl Plugin for Web {
    /// The name the Plugin reports.
    const NAME: &'static str = "web";
    /// This crate's version.
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const PACKS: &'static [PackInfo] = &[INFO];

    /// Builds the fetch client over the default policy and the search
    /// client, and starts the runtime. It refuses the load when one of
    /// the three cannot be built, and it never panics.
    fn load() -> Result<Web, Refusal> {
        Web::with_fetch_config(FetchConfig::default())
    }

    fn new_pack(&self, _pack: &str) -> Result<Box<dyn Pack>, Refusal> {
        Ok(Box::new(WebPack {
            fetch: self.fetch.tool(self.requests.handle().clone()),
            search: WebSearch::new(self.search.clone(), self.requests.handle().clone()),
        }))
    }

    fn tool_help(&self, pack: &str, tool: &str) -> &str {
        if pack != PACK_NAME {
            return "";
        }
        match tool {
            FETCH => FETCH_HELP,
            SEARCH => SEARCH_HELP,
            _ => "",
        }
    }
}

/// One run's instance of the Pack: its two tools, `fetch` and `search`.
/// It holds only what every run shares: a clone of each client, sharing
/// the fetch client's connection pool and the search client's connection
/// pools and rate limiter, plus the handle of the Plugin's runtime.
struct WebPack {
    fetch: WebFetch,
    search: WebSearch,
}

impl Pack for WebPack {
    fn tools(&self) -> Vec<ToolInfo> {
        vec![
            ToolInfo::new(
                FETCH,
                self.fetch.description(),
                self.fetch.parameters_schema(),
            ),
            ToolInfo::new(
                SEARCH,
                self.search.description(),
                self.search.parameters_schema(),
            ),
        ]
    }

    fn call<'a>(&'a self, call: ToolCall<'a>) -> BoxFuture<'a, Result<ToolOutput, ToolError>> {
        Box::pin(async move {
            // The arguments are parsed once, here, and each tool reads the
            // value.
            let result = match arguments(call.arguments()) {
                Ok(args) => match call.tool() {
                    FETCH => self.fetch.call(args).await,
                    SEARCH => self.search.call(args, call.resources()).await,
                    other => Err(ToolError::new(
                        ToolErrorKind::Other,
                        format!("web has no tool named {other}"),
                    )),
                },
                Err(err) => Err(err),
            };
            match (call.caller(), result) {
                (Caller::Model, Err(err)) => Ok(ToolOutput::trusted(err.message().to_owned())),
                (_, result) => result,
            }
        })
    }
}

/// The value of `text`, the JSON text of a call's arguments. The Harness
/// sends the text of a value it holds, so only another Host can send text
/// that is not JSON.
fn arguments(text: &str) -> Result<Value, ToolError> {
    serde_json::from_str(text).map_err(|_| {
        ToolError::new(
            ToolErrorKind::InvalidArguments,
            "web: the call's arguments are not valid JSON",
        )
    })
}

/// The text of `error`, and after it the text of each of its causes that
/// adds something. A client keeps the reason it could not be built, such
/// as a TLS backend that did not start, in the causes of its error.
fn chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        let reason = error.to_string();
        if !text.ends_with(&reason) {
            text.push_str(": ");
            text.push_str(&reason);
        }
        cause = error.source();
    }
    text
}

#[cfg(test)]
#[path = "web-tests.rs"]
mod tests;
