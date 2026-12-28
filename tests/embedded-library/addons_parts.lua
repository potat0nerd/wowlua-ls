-- What another file defines on them.
local named = _G["EmbeddedNamed"]
function named:Part() end
named.size = 5

local renamed = _G["EmbeddedOther"]
function renamed:Part() end

function EmbeddedAssigned:Part() end

local hidden = LibStub("AceAddon-3.0"):GetAddon("EmbeddedHidden")
function hidden:Part() end
--              ^ hover: (method) function EmbeddedHidden:Part()

local _, ns = ...
local kept = ns.kept
function kept:Part() end
function ns:OnNamespace() end
ns.value = 1
