---@diagnostic disable: empty-block
-- Project targets Retail + the PTR via `.wowluarc.json`.

-- The next patch's API isn't on the live realms…
C_Housing.RequestNewVisitCode()
-- ^ diag: wrong-flavor-api ~not available in flavor 'Retail' (available in: PTR)
-- …and what it removes isn't on the PTR.
C_HousingDecor.IsGridVisible()
-- ^ diag: wrong-flavor-api ~not available in flavor 'PTR'
-- One it keeps as a deprecation fallback still is.
C_HousingBasicMode.IsGridVisible()
C_MawBuffs.HasAnyMawBuffs()

-- The PTR reports `WOW_PROJECT_MAINLINE`, so the check covers both.
if WOW_PROJECT_ID == WOW_PROJECT_MAINLINE then
    C_Housing.RequestNewVisitCode()
    -- ^ diag: wrong-flavor-api
else
    C_SwingTimer.IsTargetWithinSwingRange(Enum.PlayerSwingType.MainHand)
end

-- Testing for the API itself is what tells them apart.
if C_Housing.RequestNewVisitCode then
    C_Housing.RequestNewVisitCode()
end

---@flavor-narrows ptr
---@return boolean
local function IsTestRealm() return GetCurrentRegion() == 72 end

if IsTestRealm() then
    C_Housing.RequestNewVisitCode()
else
    C_HousingDecor.IsGridVisible()
end
