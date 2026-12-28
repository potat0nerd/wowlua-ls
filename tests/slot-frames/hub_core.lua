local _, T = ...
-- A frame of a declared class another file writes nested frames on, through a local
-- typed as the class.
---@class LedgerHub
local Hub = CreateFrame("Frame", "LedgerHubFrame", UIParent)
T.HubFrame = Hub
