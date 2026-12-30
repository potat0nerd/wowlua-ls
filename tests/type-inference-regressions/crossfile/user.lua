-- 2.1: `_G.RegCloneValue = cloneValue` preserves `@generic T` cross-file.
local _cloned = RegCloneValue({ id = 1 })
--    ^ hover: (local) _cloned: {\n  id: number\n}

-- 2.2b: Chained deferred table field (`StepB` -> `StepA`) preserves return type.
local BuildDisplay = RegMod.StepB.BuildDisplay
local _info = BuildDisplay()
--    ^ hover: (local) _info: RegResultInfo {\n  label: string\n}

-- 2.2a: Standalone method call on a deferred-assigned frame child resolves its
-- cross-file harvested boolean return type (no false `non-boolean-condition`).
local hostPanel

local function refresh()
    if hostPanel == nil then return end
    local list = hostPanel.List
    if list:IsReady() then
        --  ^ hover: (method) function RegListTemplate:IsReady()\n-> boolean
        local _ok = 1
        local _ = _ok
    end
end

local function build()
    hostPanel = CreateFrame("Frame")
    hostPanel.List = CreateFrame("Frame", nil, hostPanel, "RegListTemplate")
end

build()
refresh()

-- 1.2 (cross-file): Method defined in another file inherits parameter types
-- from the class's own `@field` declaration in `defs.lua`.
function RegMod:Compute(count)
    local _n = count
    --    ^ hover: (local) _n: number
    return _n
end
RegMod:Compute(1)
