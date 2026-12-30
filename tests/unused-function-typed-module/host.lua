-- Custom module host whose method names collide with AceAddon's stub
-- `@defclass` / backtick-generic `NewModule` and `GetModule`.
---@class CustomModuleBase

---@class CustomHost
local _, Host = ...

---@param name string
---@return CustomModuleBase
function Host:NewModule(name)
    return {}
end

---@param name string
---@return CustomModuleBase
function Host:GetModule(name)
    return {}
end

-- Optional `@type T?` on a `LibStub:NewLibrary` local (the `if not Lib then return end` idiom).
---@class OptionalLib
---@field label string
---@type OptionalLib?
local OptionalLib = LibStub:NewLibrary("OptionalLib", 1)
if not OptionalLib then return end
OptionalLib.label = "ok"

---@return number
function OptionalLib:Ping()
    return 42
end

function OptionalLib:UnusedPing()
    return 0
end
