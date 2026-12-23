# Search from Lua

Declare `uses: [web]`. The tool returns JSON text. Decode it before reading fields. An empty list is a successful search.

```lua
local ok, raw = pcall(function()
  return tools.call("web/search", {query = args.text, count = 5})
end)
if not ok then return "Search failed" end
local results = json.decode(raw).results
if #results == 0 then return "No matches" end
local titles = {}
for i, result in ipairs(results) do
  titles[i] = result.title
end
return models.infer("Group these titles by topic.\n" .. untrusted(json.encode(titles)))
```

To let the model search directly, use `tools.offer("web/search")` before `models.loop()`. URL filters select which results to keep. Treat titles and snippets as external content. The Plugin sends them without an automatic `untrusted` wrapper.

# Reading results

The response includes the normalized query and a list of results. Each result has a title, URL and description.

```json
{
  "query": "rust async runtime",
  "results": [
    {
      "title": "Tokio",
      "url": "https://tokio.rs/",
      "description": "An asynchronous runtime for Rust."
    }
  ]
}
```

Check for `age`, `site_name` and `extra_snippets` before using these optional fields. You can get fewer results than requested. Search removes fragments, default ports and tracking parameters, merges duplicate URLs, applies domain filters and keeps up to two results per host, grouping `www` with the bare host.

# Configuration and errors

The Host supplies a version 1 `runvil/web-search` resource for the Runvil Gateway or Brave Web Search. The Gateway accepts a URL and optional key. Brave requires a key and accepts a custom base URL. Both honor system proxies and support `max_rps`. One Plugin instance shares a client and rate limiter. Brave defaults to one request per second and the Gateway defaults to no local pacing.

Invalid arguments, missing configuration, request failures and invalid replies raise a tool error in Lua. Model calls receive error text. The request timeout is 30 seconds. Response limits are 256 KiB for the Gateway and 8 MiB for Brave.
