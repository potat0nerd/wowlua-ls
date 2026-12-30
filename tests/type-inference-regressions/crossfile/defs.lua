-- Cross-file module root + generic local exported to `_G`.

---@class RegResultInfo
---@field label string

---@class RegModule
---@field StepA table
---@field StepB table
---@field Compute fun(self: RegModule, count: number)
RegMod = {}

---@generic T
---@param orig T
---@return T
local function cloneValue(orig)
    return orig
end
_G.RegCloneValue = cloneValue
