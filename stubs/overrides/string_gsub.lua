---@meta string_gsub_override
--- Override: a replacement function is called with the captures, which are strings

---Returns a copy of s in which all (or the first `n`, if given) occurrences of the `pattern` (see [§6.4.1](command:extension.lua.doc?["en-us/51/manual.html/6.4.1"])) have been replaced by a replacement string specified by `repl`.
---
---[View documents](command:extension.lua.doc?["en-us/51/manual.html/pdf-string.gsub"])
---
---@param s string | number
---@param pattern string | number
---@param repl string | number | table | fun(...: string): ...any a function gets the pattern's captures, or the whole match if it has none; nil or false keeps the match
---@param n? integer
---@return string
---@return integer count
---@nodiscard
---@secret-args untainted n
function string.gsub(s, pattern, repl, n) end
