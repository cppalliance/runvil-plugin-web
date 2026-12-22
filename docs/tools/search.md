# Usage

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
