---@meta _
-- Ketho types `...` as one type `A`, which the first argument binds, so a callback
-- taking two arguments of different types was refused its second.

---Calls `func` with the given arguments, without tainting the caller. An error in it is
---reported to the error handler, and the call returns nothing.
---@generic F
---@param func F
---@param ... params<F>
---@return returns<F>
function securecallfunction(func, ...) end

---Calls a function, or the global function of that name, with the given arguments,
---without tainting the caller. An error in it is reported to the error handler, and the
---call returns nothing.
---@generic F
---@overload fun(funcName: string, ...: any): ...any
---@param func F
---@param ... params<F>
---@return returns<F>
function securecall(func, ...) end
