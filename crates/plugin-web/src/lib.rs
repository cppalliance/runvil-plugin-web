//! `plugin-web` - the web Plugin. It inserts one Pack, `runvil/web`,
//! which gives a run two tools: one that searches the web, and one that
//! fetches a page from it.
//!
//! The Pack's id is `web`, and it has two tools:
//!
//! | Lua id | Name the model calls | What a call does |
//! |---|---|---|
//! | `web/fetch` | `web_fetch` | Fetches one page and answers its main content as markdown. |
//! | `web/search` | `web_search` | Runs one web search and answers a list of results. |
//!
//! A script calls a tool by its Lua id, `tools.call("web/fetch", { url
//! = "https://example.com/" })`, and offers it to the model with
//! `tools.offer("web/fetch")`. Neither tool sets a wire name, so the
//! Host derives the name the model calls each by from its Lua id.
//!
//! The Pack has no prelude, so declaring it, as in `uses: [web]`, only
//! makes it required. It takes no configuration. A Host says where a
//! search goes in its resources, which every tool call is lent. The
//! fetch tool needs nothing from a Host.
//!
//! `cargo build -p plugin-web --release` writes `plugin_web.dll` on
//! Windows, `libplugin_web.so` on Linux, and `libplugin_web.dylib` on
//! macOS to `target/release`; that one file is what goes in a Host's
//! Plugin directory.
//!
//! # The fetch tool
//!
//! A call names a `url`. It may also name `max_chars`, the most
//! characters of text to answer, and `raw`, which skips article
//! extraction. The tool sends one GET request and chooses how to render
//! the response from its `Content-Type`. For an HTML page, it extracts
//! the main article with `readabilityrs` and renders it to markdown.
//! When the call asks for `raw`, `htmd` converts the whole page to
//! markdown. It also does so in place of the article when the article is
//! empty, and when it is too small a part of the page and the whole page
//! fits in `max_chars`. Any other text body, such as JSON, XML, or plain
//! text, is decoded and returned verbatim. The tool refuses every other type, and a response that
//! declares none.
//!
//! The answer is trusted output: three header lines, then a blank line,
//! then the text. The header lines are `url:`, the final URL after
//! redirects cleaned by [`runvil_client::clean_web_url`] (which removes
//! `#fragment`, default `http:80` and `https:443` ports, and tracking
//! query parameters while keeping other query parameters); `truncated:`;
//! and `extraction:`, how the text was made. The outbound `GET` sends
//! the caller's query string unchanged, and relative links in HTML
//! resolve against the cleaned final URL. The text is cut at `max_chars`
//! characters, which is never over 40,000. A call that leaves `max_chars`
//! out gets a tenth of the context window of the model that asked for it,
//! at about four characters a token, so two fifths of a character per
//! token: 3,200 characters for a window of 8,000 tokens, and 40,000 for one
//! of 100,000 tokens or more. A call with no model, such as one a script
//! makes, gets 40,000.
//!
//! A call fails as invalid arguments when its arguments do not match the
//! tool's parameters, and when the fetch policy can never fetch its URL:
//! one that does not parse, holds a user name or a password, names a
//! port outside the policy, has an IP address for its host, or resolves
//! to no address the policy allows. A call whose fetch task panics, or
//! whose page makes the rendering panic, fails with `web_fetch: the fetch
//! task did not finish`. Anything else that goes wrong is a soft failure
//! returned as trusted output for both callers, such as an HTTP error
//! status, a timeout, a refused redirect, a body over the size cap, or a
//! type the tool does not render. For hard failures represented by
//! `ToolError` (invalid arguments, policy-refused URLs, or a panicked
//! fetch task), a model call receives the error message as trusted
//! output, while a script call receives the `ToolError`.
//!
//! # The fetch policy
//!
//! The model supplies the URL, so the tool is the server-side request
//! forgery (SSRF) boundary between an untrusted argument and the
//! network. It enforces the built-in default fetch policy, and nothing a
//! Host or a prompt passes changes that policy:
//!
//! - The scheme is `https`, the port is 80 or 443, and the URL holds no
//!   user name and no password.
//! - The host is a name and never an IP address. Each address the name
//!   resolves to is checked as the connection is made, and one that is
//!   not public is dropped: loopback, private, link-local, and every
//!   other range in the table in `address.rs`. A name with no address
//!   left is refused.
//! - Each redirect is checked the same way before it is followed. At
//!   most 5 are followed, and none from `https` to `http`.
//! - A body over 8 MiB, counted after decompression, is refused. A body
//!   of flat text, such as `text/plain`, is cut there instead, because
//!   its start is still of use. A connection has 5 seconds to open, and
//!   a whole request has 20 seconds.
//!
//! # The search tool
//!
//! A call names a `query` of at most 400 characters. It may also name
//! `count`, the most results to answer, from 1 to 20; `freshness`, one
//! of `pd`, `pw`, `pm`, and `py`, for the past day, week, month, and
//! year; `country` and `search_lang`, a country code and a language
//! code; `safesearch`, one of `off`, `moderate`, and `strict`; and
//! `include_domains` and `exclude_domains`, each a list of at most 20
//! hostnames, which keep and drop the results from those hosts. The tool
//! refuses an argument it does not know.
//!
//! The tool delegates to [`runvil_client::WebSearchClient`], which sends
//! the validated search either to the Runvil Gateway (`POST` of the
//! Gateway's web search request) or directly to Brave Web Search (`GET
//! {base_url}/web/search`), according to the `runvil/web-search` entry
//! of the Host's resources. On the Gateway path, an option the call
//! leaves out and an empty domain list are omitted from the JSON body so
//! the Gateway applies its defaults, and the Gateway checks stricter
//! backend rules such as country and language codes. On the direct Brave
//! path, the client validates two-letter ASCII country codes, two- or
//! three-letter ASCII language codes, and multi-label domain names
//! before waiting to send, cleans HTML markup and character
//! references, caps titles at 512 characters, descriptions at 2,048
//! characters, and `extra_snippets` at 3 snippets of 600 characters
//! each, canonicalizes result URLs with [`runvil_client::clean_web_url`]
//! (removing `#fragment`, default ports, and tracking query parameters
//! such as `utm_*`, `fbclid`, `gclid`, and `srsltid`), deduplicates
//! identical cleaned URLs, filters domains, and keeps at most two
//! results per host (grouping `www.` with its bare host).
//!
//! The answer is trusted output: compact JSON holding an object with the
//! normalized `query` and a `results` array. Each result has a `title`,
//! a `url`, and a `description`, plus `age`, `site_name`, and
//! `extra_snippets` when present.
//!
//! A call that fails says why in its message, and its kind is one of
//! four:
//!
//! - Invalid arguments, when the arguments fail schema or bound checks,
//!   or fail Brave's country, language, or domain checks on a direct
//!   Brave entry. Schema and bound checks run before the resource entry
//!   is read, so invalid arguments fail the same way under every Host.
//! - A transport failure, when the Host offers no web search, with
//!   `web_search: the host offers no web search right now`, when the
//!   request or response read fails, and when the 30-second exchange
//!   timeout expires (`web_search: request timed out`). The timer starts
//!   after the initial wait to send and includes retries.
//! - A backend failure, when the Gateway or Brave answers a non-success
//!   status, and when it answers a reply the client rejects: one over
//!   the size cap (256 KiB from the Gateway, 8 MiB from Brave), one that
//!   is not UTF-8, one that fails to parse as a search reply, or a
//!   Gateway reply in which a result has a blank `url`. The failure for
//!   an error status quotes the upstream error body, cut at 2000 bytes,
//!   redacted of any `api_key`, and escaped of control characters, or
//!   says that the body could not be read.
//! - An other failure, when the Host's entry is not version 1 or does
//!   not match a version-1 Gateway or Brave shape, with
//!   `web_search: the host's runvil/web-search entry is not version 1`,
//!   when a Brave key cannot be encoded in an HTTP header, and when the
//!   task of the search does not come to its end, with
//!   `web_search: the search task did not finish`.
//!
//! On a script call, these failures are returned as `ToolError` with
//! those kinds. On a model call, any failure is returned as trusted
//! output holding the error message.
//!
//! # Where a search goes
//!
//! Every tool call is lent the Host's resources: the JSON text of an
//! object keyed by resource name, as it was when the call started. The
//! search tool reads one entry of it, `runvil/web-search`, via
//! [`runvil_client::WebSearchResource::from_resources_json`]. Version 1
//! supports two backend shapes.
//!
//! A Gateway entry names the Gateway's web search route:
//!
//! ```text
//! {"runvil/web-search":{"api_key":"...","url":"http://127.0.0.1:52814/v1/tools/web_search","version":1}}
//! ```
//!
//! - `version` is 1, checked before any other field so a later version
//!   fails as `not version 1`. `provider` is omitted or `"gateway"`.
//! - `url` is the address of the Gateway's web search route.
//! - `api_key` is optional. When present and non-empty, the request
//!   sends `Authorization: Bearer <api_key>`. When absent or empty, the
//!   request omits `Authorization` so a loopback Gateway admits the
//!   caller.
//!
//! A direct Brave entry names Brave Web Search. Every Plugin receiving
//! these resources can read the key, so the Host must trust each one:
//!
//! ```text
//! {"runvil/web-search":{"api_key":"...","base_url":"https://api.search.brave.com/res/v1","max_rps":1.0,"provider":"brave","version":1}}
//! ```
//!
//! - `version` is 1 and `provider` is `"brave"`.
//! - `api_key` is required and sent in `X-Subscription-Token`.
//! - `base_url` is optional and defaults to
//!   `https://api.search.brave.com/res/v1`.
//! - `max_rps` is optional on both entry shapes. Direct Brave defaults
//!   to `1.0` request per second; Gateway entries default to unpaced.
//!
//! Each loaded [`Web`] owns one [`runvil_client::WebSearchClient`].
//! Packs across Hosts and prompts share its connection pools and one
//! limiter per Brave key. Every attempt, including a retry, respects the
//! key's spacing and cooldown. A new URL or rate preserves a wait already
//! in effect. A different key proceeds independently, as does the Gateway.
//! Switching back to the first key honors its remaining wait.
//!
//! When a Host leaves the `runvil/web-search` entry out, the Pack and
//! its fetch tool work normally, and a search fails as a transport error
//! when called. Each call reads the entry it was lent, so a Host can
//! update where the next search goes between calls. Agent keeps the
//! resource for the active run and applies key changes to new runs.
//!
//! The search client honors the system's proxy settings, read when the
//! Plugin loads (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`,
//! and Windows and macOS system proxy settings), whereas the fetch
//! client disables proxies. Gateway requests follow up to 10 redirects
//! under reqwest's default policy, dropping `Authorization` off-origin;
//! direct Brave requests follow up to 5 safe redirects and strip
//! `X-Subscription-Token` across any origin change.
//!
//! # Where a request runs
//!
//! The Host polls a tool call on a thread of its own, and that thread
//! has no context of the Plugin's tokio runtime. A library Plugin links
//! its own copy of tokio, so the Host's runtime is no help to it. An
//! HTTP client needs that context for its sockets, its timers, and its
//! host lookups, so a call does not send its request itself. It spawns
//! the fetch or the search as a task on the Plugin's runtime and awaits
//! the task's handle, which needs no context.
//!
//! While the request is in flight, the call is parked: its step ended
//! pending, and the Host sends the next step once the task ends, which
//! wakes the call. A call the Host abandons drops its future, which
//! aborts the task. Cancelling a queued search leaves the next send
//! available to other callers. A cooldown that Brave has already reported
//! still applies to that key.
//!
//! The runtime has two worker threads, which drive the sockets and the
//! timers of every request, and it starts more threads for blocking
//! work. Two things run on those: a host name is resolved there, and an
//! HTML page is rendered to markdown there. Rendering only computes, and
//! a large page takes seconds of it, so on a worker it would stall every
//! other request. A lookup or a rendering that has started cannot be
//! aborted, so it runs to its end even when its call is dropped.
//! Dropping the Plugin instance drops the runtime, which waits for every
//! one of its threads, so an unload returns only when each lookup and
//! each rendering that is in flight has ended.
//!
//! ## Invariants
//!
//! - Depends on `runvil-plugin-sdk`, `runvil-client` (with
//!   `default-features = false`), and outside libraries alone; depends on
//!   no Engine, Harness, or Host crate, and writes no `unsafe`.
//! - The `dll` feature exports `runvil_plugin`. A Host that links the
//!   crate in turns the feature off and hands
//!   `runvil_plugin_sdk::entry::<Web>` to the Harness.
//! - The fetch policy checks every URL that a model or a redirect names
//!   before a request goes to it, and every address a host name resolves
//!   to, on every hop. An address that is not public is refused unless
//!   the policy grants that exact host and address. A load uses the
//!   default policy alone, which grants none.
//! - No fetch sends an ambient identity on any hop. The fetch client has
//!   no proxy, no cookie store, no automatic `Referer` header, and no
//!   default credentials.
//! - No output and no failure names the address a host name resolved to,
//!   or the range that blocks it.
//! - A search goes only to the Gateway or Brave backend described in the
//!   `runvil/web-search` entry of the Host's resources, and under
//!   resources without a valid version-1 entry a call sends nothing.
//! - [`Web`] owns one [`runvil_client::WebSearchClient`], cloned into
//!   every Pack instance, so concurrent searches share its HTTP
//!   connection pools and one limiter per Brave key.
//! - Keys are never printed. `runvil-client` keeps `api_key` in
//!   `SecretString`, sends it only in the outbound authentication header
//!   (`Authorization` for a Gateway, `X-Subscription-Token` for Brave,
//!   stripped on cross-origin redirects), redacts it from upstream error
//!   bodies, and omits keys and endpoint URLs from `Debug` text and
//!   resource-parse failures.
//! - Every output of both tools is trusted. On a model call, any
//!   `ToolError` is mapped to trusted output with its message; on a
//!   script call, `ToolError` is returned as-is.
//! - The Plugin instance owns a tokio runtime with two worker threads,
//!   with I/O and time on, and every request, a fetch and a search
//!   alike, runs as a task on it. Dropping the instance drops the
//!   runtime, which joins its threads, so an unload leaves no thread
//!   behind.
//! - A call awaits the task of its request, and dropping the call aborts
//!   the task.
//! - An HTML page is rendered, and a host name is resolved, on a thread
//!   the runtime starts for blocking work, never on one of its two
//!   workers, which drive the sockets and the timers of every request.
//! - Production code keeps nothing in a `static`, so an unload frees
//!   everything the Plugin holds. The table of blocked ranges is a
//!   constant.
//! - `load` refuses when the fetch client, the search client, or the
//!   runtime cannot be built, and it never panics.

mod address;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the Plugin is handed no configuration, so only the crate's tests build a custom fetch policy"
    )
)]
mod config;
mod error;
mod fetch;
#[cfg(test)]
mod mock_gateway;
mod redirect;
mod resolver;
mod response;
mod search;
mod task;
mod url_policy;
mod web;

pub use crate::web::Web;

#[cfg(feature = "dll")]
runvil_plugin_sdk::export_plugin!(Web);
