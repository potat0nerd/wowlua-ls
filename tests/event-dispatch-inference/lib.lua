-- Library module defining event-dispatcher initializers and factories,
-- including one wrapped in a metatable proxy (lifted as `FunctionSig`).
local addon = {}

function addon:Initialize(parent, name)
    parent.name = name
    parent.frame = CreateFrame("Frame")
    parent.frame:SetScript("OnEvent", function(self, event, ...)
        if parent[event] and type(parent[event]) == "function" then
            parent[event](parent, ...)
        end
    end)
end

function addon:NewModule(name)
    local module = {
        name = name,
        frame = CreateFrame("Frame"),
    }
    module.frame:SetScript("OnEvent", function(self, event, ...)
        if module[event] and type(module[event]) == "function" then
            module[event](self, ...)
        end
    end)
    return module
end

---@generic T: table
---@param t T
---@return T
local function wrapProxy(t)
    local proxy = {}
    setmetatable(proxy, {
        __index = function(_, k)
            return t[k]
        end,
    })
    return proxy
end

DirectEventLib = addon
ProxyEventLib = wrapProxy(addon)
