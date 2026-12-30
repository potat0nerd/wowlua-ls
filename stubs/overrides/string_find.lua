---@meta string_find_override
--- Override: string.find returns correlated (start, end, ...captures) or nil

---Looks for the first match of `pattern` (see [§6.4.1](command:extension.lua.doc?["en-us/51/manual.html/6.4.1"])) in the string.
---
---[View documents](command:extension.lua.doc?["en-us/51/manual.html/pdf-string.find"])
---
---@param s string | number
---@param pattern string | number
---@param init? integer
---@param plain? boolean
---@return (integer, integer, ...string) | (nil)
---@nodiscard
---@secret-args untainted init
function string.find(s, pattern, init, plain) end
