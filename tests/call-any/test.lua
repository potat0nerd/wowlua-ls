---@diagnostic disable: unused-function, unused-local
---@param object table
---@param callback any
---@param known fun()
local function calls(object, callback, known)
    callback()
--  ^ diag: call-any ~type(callback) == "function"
    object:RegisterEvent("EVENT")
--         ^ diag: call-any ~type(object.RegisterEvent) == "function"
    object.RegisterEvent(object, "EVENT")
--         ^ diag: call-any
    object[1]()
--  ^ diag: call-any
    if callback ~= nil then callback() end
--                          ^ diag: call-any
    if type(callback) == "function" then callback() end
    if type(object.RegisterEvent) == "function" then
        object:RegisterEvent("EVENT")
        object.RegisterEvent(object, "EVENT")
    end
    known()
    local a, b = callback()
--               ^ diag: call-any
end

---@param object table
local function registerEventsForEntity(object)
    for name, handler in pairs(object) do
        if type(handler) == "function" and strupper(name) == name then
            object:RegisterEvent(name)
--                 ^ diag: call-any
        end
    end
end

---@param object table
local function guarded(object)
    if type(object.RegisterEvent) ~= "function" then return end
    object:RegisterEvent("EVENT")
end
