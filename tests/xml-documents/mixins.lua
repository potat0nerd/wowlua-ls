-- What the XML files in ui/ name.
DemoPanelMixin = {}

function DemoPanelMixin:OnLoad()
    self:SetAlpha(1)
end

---@param button string
function DemoPanelMixin:OnClick(button)
    print(button)
end

---@class DemoRowMixin
DemoRowMixin = {}

function DemoRowMixin:OnEnter()
end

-- Runs when the panel shows.
function DemoPanel_OnShow()
end

CreateFont("DemoLuaFont")

-- Its class has another name.
---@class Demo.Card : Frame
DemoCardMixin = {}

function DemoCardMixin:OnCardLoad()
end

-- Filled in only once this runs.
function DemoCreateLateMixin()
    DemoLateMixin = {}
    function DemoLateMixin:OnLateLoad()
    end
end
