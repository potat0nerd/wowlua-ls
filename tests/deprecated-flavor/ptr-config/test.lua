-- Addon explicitly targets PTR only (`flavors = ["ptr"]`).
-- APIs newly deprecated on PTR (e.g. `Deprecated_12_2_0.lua`) warn here,
-- while in-place backward-compat shims wrapping still-live APIs do not.
local _snap = C_HousingBasicMode.IsGridSnapEnabled()
--            ^ diag: deprecated
local _budget = C_HousingDecor.GetSpentPlacementBudget()
--                             ^ hover: (field) function GetSpentPlacementBudget()\n-> totalCost: number
