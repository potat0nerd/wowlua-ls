---@diagnostic disable: unused-local
local _AddonName, _Addon = ...

-- 1. Cross-file initializer wrapped through a proxy (`FunctionSig` path, EchoAddon pattern).
ProxyEventLib:Initialize(_Addon, _AddonName)

function _Addon:PLAYER_ENTERING_WORLD(isInitialLogin, isReloadingUi)
    local a = isInitialLogin
--        ^ hover: (local) a: boolean
    local b = isReloadingUi
--        ^ hover: (local) b: boolean
end

-- Explicit `@param` annotation always wins over inferred event payload.
---@param custom number
function _Addon:ADDON_LOADED(custom, containsBindings)
    local c = custom
--        ^ hover: (local) c: number
    local cb = containsBindings
--        ^ hover: (local) cb: boolean
end

-- 2. Cross-file direct initializer (`Function` path).
local directHost = {}
DirectEventLib:Initialize(directHost, "Direct")

function directHost:PLAYER_ENTERING_WORLD(isInitialLogin, isReloadingUi)
    local a = isInitialLogin
--        ^ hover: (local) a: boolean
    local b = isReloadingUi
--        ^ hover: (local) b: boolean
end

-- 3. Cross-file factory returning an event dispatcher (`EventDispatchTarget::Return`).
local mod = DirectEventLib:NewModule("SubMod")

function mod:ADDON_LOADED(addonName, containsBindings)
    local n = addonName
--        ^ hover: (local) n: string
    local b = containsBindings
--        ^ hover: (local) b: boolean
end

-- 4. Same-file `frame:SetScript("OnEvent", function(self, event, ...) self[event](self, ...) end)`.
local evFrame = CreateFrame("Frame")
evFrame:SetScript("OnEvent", function(self, event, ...)
    self[event](self, ...)
end)

function evFrame:PLAYER_ENTERING_WORLD(isInitialLogin, isReloadingUi)
    local a = isInitialLogin
--        ^ hover: (local) a: boolean
    local b = isReloadingUi
--        ^ hover: (local) b: boolean
end

-- Unrelated `Frame` in the same file must NOT inherit the dispatcher.
local plainFrame = CreateFrame("Frame")
function plainFrame:PLAYER_ENTERING_WORLD(x)
    local v = x
--        ^ hover: (local) v: ?
end

-- 5. Same-file separate handler table without `self` (`handlers[event](...)`).
local handlers = {}
local router = CreateFrame("Frame")
router:SetScript("OnEvent", function(_, event, ...)
    local fn = handlers[event]
    if fn then fn(...) end
end)

function handlers.PLAYER_ENTERING_WORLD(isInitialLogin, isReloadingUi)
    local a = isInitialLogin
--        ^ hover: (local) a: boolean
    local b = isReloadingUi
--        ^ hover: (local) b: boolean
end

-- 6. Same-file dispatcher that passes `(self, event, ...)` via a local handler function.
local withEvent = CreateFrame("Frame")
local function onEventWithName(self, event, ...)
    if self[event] then self[event](self, event, ...) end
end
withEvent:SetScript("OnEvent", onEventWithName)

function withEvent:PLAYER_ENTERING_WORLD(event, isInitialLogin, isReloadingUi)
    local e = event
--        ^ hover: (local) e: string
    local a = isInitialLogin
--        ^ hover: (local) a: boolean
    local b = isReloadingUi
--        ^ hover: (local) b: boolean
end

-- 7. AceEvent subclass (passes `(self, event, ...)`).
---@class MyInferredAceAddon : AceEvent-3.0
local AceObj = {}

function AceObj:PLAYER_ENTERING_WORLD(event, isInitialLogin, isReloadingUi)
    local e = event
--        ^ hover: (local) e: string
    local a = isInitialLogin
--        ^ hover: (local) a: boolean
    local b = isReloadingUi
--        ^ hover: (local) b: boolean
end
