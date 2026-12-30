-- Step A writes a deferred table field on `RegMod`.
RegMod.StepA = {}
local StepA = RegMod.StepA

---@return RegResultInfo
local function fetchInfo()
    return { label = "ok" }
end
StepA.FetchInfo = fetchInfo
