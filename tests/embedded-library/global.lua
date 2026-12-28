---@diagnostic disable: unused-local, create-global
-- A library its file also keeps in a global of another name, which other files add to.
local lib, oldMinor = LibStub:NewLibrary("EmbeddedTimer-1.0", 1)
if not lib then return end
_G["EmbeddedTimer"] = lib

function lib:Own() return 1 end
--           ^ hover: (method) function EmbeddedTimer-1.0:Own()\n  -> number
