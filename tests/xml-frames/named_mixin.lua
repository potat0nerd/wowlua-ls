-- Mixins whose `@class` has another name than the global XML mixes in.

---@class Demo.Card : Frame
---@field rows number[]
DemoCardMixin = {}

---@return number
function DemoCardMixin:Count()
    return #self.rows
end

---@class Demo.Field : Demo.Card
DemoFieldMixin = {}

function DemoFieldMixin:Commit()
    return self:Count()
end
