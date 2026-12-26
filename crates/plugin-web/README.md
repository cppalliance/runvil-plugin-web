# Web Plugin

This crate is the web Plugin, built on `runvil-plugin-sdk` and `runvil-client` (`default-features = false`) as a dynamic library for a Host's Plugin directory. It inserts the Pack `runvil/web`, which gives a prompt three tools for public search (`web/search`), reading pages as Markdown (`web/fetch`) and saving original response bytes (`web/download`).

The fetch tool is the security boundary between a model-chosen URL and the network: it checks every URL that a model or a redirect names, it revalidates every resolved address on every hop, and it refuses non-public destinations. After following redirects, it cleans the final URL with `runvil_client::clean_web_url` (removing `#fragment`, default ports, and tracking query parameters while sending the caller's query string unchanged on the outbound `GET`) before writing the `url:` provenance header and resolving relative links. The fetch policy is fixed.

The search tool delegates to `runvil_client::WebSearchClient` for direct Brave Web Search. The Host's version 1 `runvil/web-search` entry requires `provider: "brave"` and `api_key` and accepts optional `base_url` and `max_rps`. Share the entry only with trusted Plugins. Search honors system proxies.

A nonempty startup settings object fixes the search entry until the Plugin unloads. If that object contains only unrelated settings, search stays unavailable even when a call supplies a key. With an empty startup object (`{}`), the Plugin reads each call's resources, so the next call picks up key changes and removals. Fetch and download work in either mode. Agent reads settings at startup. Restart the Agent daemon after rotating or removing a key.

The client cleans markup and character references, canonicalizes result URLs with `runvil_client::clean_web_url`, and caps descriptions at 2,048 characters and `extra_snippets` at 3 snippets of 600 characters each. After domain filtering, the Plugin skips links to PDFs before the client merges duplicate URLs, applies the two-result limit per site (grouping `www.` with its bare domain), and counts results. Later hits in the same response can replace skipped PDFs.

Each `Web` instance pools connections and paces concurrent searches per Brave key across runs. The client sends the key in `X-Subscription-Token`, strips it on cross-origin redirects and redacts it from errors and `Debug` text.
