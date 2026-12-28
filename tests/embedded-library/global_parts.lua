-- Parts of the library `global.lua` creates, defined through its global.
local lib = _G["EmbeddedTimer"]
function lib:FromLocal() return "a" end
lib.speed = 5

-- A function in a table of the library isn't one of the library itself.
lib.Math = {}
---@param a number
function lib.Math.Percent(a) return a end
---@param a number
---@param b number
function lib:Percent(a, b) return a + b, self:FromLocal(1) end
--                                                      ^ diag: redundant-parameter

function EmbeddedTimer:FromGlobal() return true end
EmbeddedTimer.label = "x"
