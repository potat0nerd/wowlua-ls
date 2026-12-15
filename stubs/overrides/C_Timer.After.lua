---@meta _
-- Blizzard documents one callback type for all of `C_Timer`, `fun(cb: FunctionContainer)`,
-- but only `NewTimer` and `NewTicker` pass their callback the timer: `After` calls it with
-- no arguments, so a method passed as one gets no `self`.

---Calls `callback` once, `seconds` from now. The callback receives no arguments.
---@param seconds number
---@param callback FunctionContainer | fun()
function C_Timer.After(seconds, callback) end
