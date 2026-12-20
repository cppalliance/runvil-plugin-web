# Web Plugin

This crate is the web Plugin, built on `runvil-plugin-sdk` and `runvil-client` (`default-features = false`) as a dynamic library for a Host's Plugin directory. It inserts the Pack `runvil/web`, which gives a prompt two tools: a search tool, `web/search`, and a fetch tool, `web/fetch`.

The fetch tool is the security boundary between a model-chosen URL and the network: it checks every URL that a model or a redirect names, it revalidates every resolved address on every hop, and it refuses non-public destinations. The Plugin is handed no configuration, so nothing grants an exception.

The search tool delegates to `runvil_client::WebSearchClient`, reading the `runvil/web-search` entry of a Host's resources on each call to reach either the Runvil Gateway (`url` and optional `api_key`) or Brave Web Search directly (`provider: "brave"`, `api_key`, optional `base_url`, and optional `max_rps`). One shared client on `Web` pools connections and paces concurrent searches across runs, while keeping credentials confined to outbound authentication headers and redacted from error messages, tool output, and `Debug` text. When a Host provides no `runvil/web-search` entry, the Pack and `web/fetch` work normally, and `web/search` fails when called.
