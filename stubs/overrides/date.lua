---@meta _
-- Ketho's vendor stub, inherited from LuaLS, returns `string|osdate` whatever the
-- format. A format starting with `*t` (or `!*t`, UTC) gives the table, every other
-- one a string.

---Returns the date and time formatted by `format`, as `strftime` does; with the
---format `"*t"` (or `"!*t"` for UTC), a table of the date's parts.
---
---[Wiki](https://warcraft.wiki.gg/wiki/API_date)
---@overload fun(format: "*t"|"!*t", time?: number): osdate
---@param format? string
---@param time? number
---@return string
---@nodiscard
---@secret-args untainted time
function date(format, time) end
