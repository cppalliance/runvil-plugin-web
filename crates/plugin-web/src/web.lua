-- Keep the body private to the script. Only successful, complete reads replace a file.
local function fetch_to_store(path, url)
    assert(type(path) == "string" and path ~= "", "expected a store path")
    local page = tools.call("web/fetch", {url=url, full=true})
    local final, cut, mode, body = page:match(
        "^url: ([^\n]+)\ntruncated: (%a+)\nextraction: ([^\n]+)\n\n(.*)$")
    if not final then return nil, page:sub(1, 512) end
    if cut ~= "false" then return nil, "Incomplete fetch" end
    if not body:find("%S") then return nil, "Empty article" end
    store.write(path, body)
    return {path=path, url=final, extraction=mode, characters=utf8.len(body), bytes=#body}
end

web = {fetch_to_store=fetch_to_store}
