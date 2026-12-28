---@diagnostic disable: create-global
-- A global named as the addon object that holds the addon's namespace, another table.
local _, private = ...
EmbeddedHub = private
local addon = LibStub("AceAddon-3.0"):NewAddon("EmbeddedHub")
function addon:Own() end
--             ^ hover: (method) function EmbeddedHub:Own()
