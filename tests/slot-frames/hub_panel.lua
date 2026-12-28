local _, T = ...
---@type LedgerHub
local Hub = T.HubFrame
local module = {}
T.module = module
function module:Init()
    Hub.Panel = CreateFrame("Frame", nil, UIParent)
    Hub.Panel.Left = CreateFrame("Frame", nil, Hub.Panel)
end

-- What a write goes through has the fields the file writes on it, also where it reads
-- none of them.
function module:Mark()
    Hub.Panel.Left.mark = 1
end
function module:Count()
    Hub.Panel.Left.counts.shown = 1
end
function module:Read()
    print(Hub.Panel.Left.mark)
--                  ^ hover: (field) Left: Frame
end
function module:Show()
    Hub.Panel.Left:SetScript("OnShow", function() Hub.Panel.Left.shown = 1 end)
end
