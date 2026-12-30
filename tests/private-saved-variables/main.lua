---@class PrivAddonNS
---@field version number
local _, ns = ...

ns.version = 1

-- PrivateSavedVariables are fields on the addon namespace table (no undefined-field).
local _db = ns.PrivAddonDB
--    ^ hover: (local) _db: any
local _charDb = ns.PrivAddonCharDB
--    ^ hover: (local) _charDb: any

-- They are NOT globals on `_G`.
local _badGlobal = PrivAddonDB
--                 ^ diag: undefined-global
