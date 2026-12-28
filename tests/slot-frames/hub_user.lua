local _, T = ...
---@type LedgerHub
local Hub = T.HubFrame
function T.ShowHub()
    Hub.Panel.Left:Show()
--            ^ hover: (field) Left: Frame
    print(Hub.Panel.missing)
--                  ^ diag: undefined-field
end
