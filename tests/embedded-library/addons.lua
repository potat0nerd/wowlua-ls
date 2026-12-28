---@diagnostic disable: unused-local, create-global
-- Addon objects `NewAddon` creates, kept in a global of the addon's name, of another
-- name, in a field, or in none.
local Named = LibStub("AceAddon-3.0"):NewAddon("EmbeddedNamed")
_G["EmbeddedNamed"] = Named
function Named:Own() end
--             ^ hover: (method) function EmbeddedNamed:Own()

local Renamed = LibStub("AceAddon-3.0"):NewAddon("EmbeddedRenamed", "AceEvent-3.0")
_G["EmbeddedOther"] = Renamed
function Renamed:Own() self.shown = true end
function Renamed:PLAYER_LOGIN() end

EmbeddedAssigned = LibStub("AceAddon-3.0"):NewAddon("EmbeddedAssignedName")
function EmbeddedAssigned:Own() end

local AceAddon = LibStub("AceAddon-3.0")
local Hidden = AceAddon:NewAddon("EmbeddedHidden", "AceEvent-3.0")
function Hidden:Own() end
Hidden.value = 1

local _, ns = ...
ns.kept = AceAddon:NewAddon("EmbeddedKept")
function ns.kept:Own() self.opened = true end
ns.keptModule = ns.kept:NewModule("EmbeddedKeptModule")
function ns.keptModule:OwnOfModule() end

-- `NewAddon` takes the table to make the object before the name.
local FromNew = AceAddon:NewAddon({}, "EmbeddedFromNew", "AceEvent-3.0")
function FromNew:Own() end
local parts = { Before = 1 }
AceAddon:NewAddon(parts, "EmbeddedFromTable")
local addon = AceAddon:NewAddon(ns, "EmbeddedNamespace", "AceEvent-3.0")
function addon:Own() end
function addon:PLAYER_LOGIN() end
