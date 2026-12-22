# Usage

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
