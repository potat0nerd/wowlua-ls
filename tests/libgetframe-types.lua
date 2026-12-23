-- The stubs/overrides/LibGetFrame-1.0.lua library override: the methods
-- `CallbackHandler:New(lib)` adds are there, and `GetUnitFrame` returns one frame
-- unless the options ask for all of them.
---@diagnostic disable: unused-local

local LGF = LibStub("LibGetFrame-1.0")
LGF.RegisterCallback("MyAddon", "GETFRAME_REFRESH", function() print("scanned") end)
LGF.RegisterCallback("MyAddon", "GETFRAME_REFRESHED", function() end)
--                              ^ diag: type-mismatch
LGF.UnregisterCallback("MyAddon", "GETFRAME_REFRESH")

local one = LGF.GetUnitFrame("player")
--    ^ hover: (local) one: Frame?
local options = { ignorePlayerFrame = false }
local withOptions = LGF.GetUnitFrame("player", options)
--    ^ hover: (local) withOptions: Frame?
local all = LGF.GetUnitFrame("player", { returnAll = true, ignoreRaidFrame = true })
--    ^ hover: (local) all: table<Frame, Frame>?
local nameplate = LGF.GetUnitNameplate("target")
--    ^ hover: (local) nameplate: Frame?
