---@meta _
---[Documentation](https://www.wowace.com/projects/libstub)

---@class LibStub
---@generic T
---@overload fun(major: `T`): T, number?
---@overload fun(major: `T`, silent: boolean): T?, number?
LibStub = {}

---@generic T
---@param major `T`
---@param silent? boolean
---@return T library
---@return number? minor
---@overload fun(self: LibStub, major: `T`, silent: boolean): T?, number?
function LibStub:GetLibrary(major, silent) end

---@generic T
---@defclass T
---@param major `T`
---@param minor number
---@return T? library nil when this version or a newer one is already loaded
---@return number? oldMinor
function LibStub:NewLibrary(major, minor) end

---@return fun(): string, table
function LibStub:IterateLibraries() end
