---@type string, CustomHost
local _, Host = ...

---@alias AlertHandler fun(self: CustomAlertsModule)

---@type CustomAlertsModule
local Mod = Host:NewModule("CustomAlerts")

---@class CustomAlertsModule
---@field IsLoaded fun(self: CustomAlertsModule): boolean
---@field GetPanel fun(self: CustomAlertsModule): table
---@field NeverCalled fun(self: CustomAlertsModule)
---@field UsedAliased AlertHandler
---@field UnusedAliased AlertHandler
---@field Sub CustomAlertsSub

---@class CustomAlertsSub
---@field DeclaredMethod fun(self: CustomAlertsSub): string

---@type CustomAlertsSub
Mod.Sub = {}

---@return boolean
function Mod:IsLoaded()
    return true
end

function Mod:NeverCalled() end
function Mod:UsedAliased() end
function Mod:UnusedAliased() end

-- Calls a method defined in another file (`methods.lua`) through this file's
-- own `@class` table (where the `@field` holds a local synthetic FunctionIndex),
-- plus an un-annotated method defined on `Mod.Sub` in `methods.lua`.
---@return table, string, number
function Mod:Bootstrap()
    local panel = Mod:GetPanel()
    local declared = Mod.Sub:DeclaredMethod()
    local extra = Mod.Sub:ExtraMethod()
    --    ^ hover: (local) extra: number
    return panel, declared, extra
end

---@class InlineMod

-- Inline `--[[@as T]]` on a `NewModule` call (without `---@class` on the
-- local) must also override the defclass name heuristic so methods land on
-- `InlineMod`, not phantom `InlineName`.
local Inline = Host:NewModule("InlineName") --[[@as InlineMod]]

---@return string
function Inline:Run()
    return "ran"
end

function Inline:UnusedInline() end
