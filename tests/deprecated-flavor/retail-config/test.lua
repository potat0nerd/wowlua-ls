-- Addon explicitly targets Retail only (`.wowluarc.json` flavors = ["retail"]).
-- A retail-sourced `@deprecated` API IS deprecated for a retail addon, so both
-- the warning fires AND the semantic token carries the `deprecated` modifier
-- (struck through). GetItemInfo is available on every flavor, so there's no
-- `wrong-flavor-api` noise.
local _name = GetItemInfo("item")
--            ^ diag: deprecated  tok: function defaultLibrary deprecated

-- Auto-generated deprecation from `loadDeprecationFallbacks` (`Shared/Deprecated_12_1_7.lua`):
local _self = BNIsSelf(1)
--            ^ diag: deprecated

-- Auto-generated deprecation from `Mainline/Deprecated_12_1_0.lua`:
local _wp = C_SuperTrack.GetNextWaypointForMap(1)
--          ^ diag: deprecated

-- In-place backward-compat shim wrapping a still-live API must NOT warn:
local _budget = C_HousingDecor.GetSpentPlacementBudget()
--                             ^ hover: (field) function GetSpentPlacementBudget()\n-> totalCost: number

-- PTR-only deprecation (`Deprecated_12_2_0.lua`) must NOT warn on Retail-only:
local _snap = C_HousingBasicMode.IsGridSnapEnabled()
--                               ^ hover: (field) function IsGridSnapEnabled()\n-> isGridSnapEnabled: boolean
