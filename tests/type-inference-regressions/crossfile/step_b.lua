-- Step B reads `RegMod.StepA.FetchInfo` (another deferred table field) and
-- exposes a body-inferred wrapper on `RegMod.StepB`.
local FetchInfo = RegMod.StepA.FetchInfo
RegMod.StepB = {}
local StepB = RegMod.StepB

local function buildDisplay()
    return FetchInfo()
end
StepB.BuildDisplay = buildDisplay
