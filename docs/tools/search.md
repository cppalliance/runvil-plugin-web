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

The Plugin filters direct PDF links and common PDF download parameters
before returning results. The list can be shorter than the requested count.
A URL without a file hint can still redirect or respond with a PDF.
Use another result if `web/fetch` reports an unsupported content type.
For a known file URL, `web/download` can save the original bytes.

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

The Host configures Brave Web Search with a version 1 `runvil/web-search` resource. It must set `provider` to `"brave"` and supply `api_key`. The optional `base_url` defaults to `https://api.search.brave.com/res/v1` and `max_rps` defaults to one request per second. Search honors system proxies. A missing or invalid resource fails before the Plugin sends a request.

Every Plugin that receives the resource can read the Brave key. The Host must share it only with trusted Plugins. Agent keeps the resource for the active run. The next run picks up a key rotation or removal.

The loaded Web Plugin's client uses one limiter per Brave key across Hosts, prompts and Packs. Each request that sends the key, including a retry or a same-origin redirect, respects that key's spacing and cooldown. Brave can specify `Retry-After` in seconds or as an HTTP date. Changing `base_url` or `max_rps` preserves an existing wait. A new key can proceed independently. Switching back to the first key resumes its remaining wait.

The initial wait happens before the 30-second timeout for the HTTP exchange, which includes retries. Cancelling a queued search leaves the next opportunity to send available to other callers. A cooldown can outlast the call that triggered it.

Invalid arguments, missing configuration, request failures and malformed or invalid replies raise a tool error in Lua. Empty result lists and omitted result sections still succeed. Model calls receive error text. The Plugin rejects Brave responses larger than 8 MiB.
