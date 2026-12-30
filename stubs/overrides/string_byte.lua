---@meta string_byte_override
--- Override: string.byte returns nil when indices are out of range or the string is empty

---Returns the internal numeric codes of the characters `s[i], s[i+1], ..., s[j]`.
---
---[View documents](command:extension.lua.doc?["en-us/51/manual.html/pdf-string.byte"])
---
---@param s string | number
---@param i? integer
---@param j? integer
---@return ...integer?
---@nodiscard
---@secret-args untainted i j
function string.byte(s, i, j) end
