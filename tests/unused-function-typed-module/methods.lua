---@type string, CustomHost
local _, Host = ...

---@type CustomAlertsModule
local Mod = Host:GetModule("CustomAlerts")

---@return table
function Mod:GetPanel()
    return {}
end

---@return number
function Mod:UnlistedOnClass()
    return 7
end

---@return string
function Mod.Sub:DeclaredMethod()
    return "declared"
end

---@return number
function Mod.Sub:ExtraMethod()
    return 99
end

function Mod.Sub:UnusedSubMethod() end

-- Deep method on a `@type Frame` local whose intermediate is not a field or
-- `@accessor` of `Frame` must NOT leak onto `Frame`.
---@type Frame
local f = CreateFrame("Frame")
function f.nonexistent:LeakedOnFrame() end
