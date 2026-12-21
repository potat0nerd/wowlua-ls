---@meta _
-- LibGetFrame-1.0 (https://github.com/mrbuds/LibGetFrame), which Ketho's stubs
-- don't have. The callback methods are the ones `CallbackHandler:New(lib)` adds.

---What `GetUnitFrame` looks for; a field left out has the library's default
---(`getDefaultOptions`). The lists hold Lua patterns of frame names.
---@class LibGetFrame-1.0.Options
---@field framePriorities? string[] the first pattern one of the unit's frames matches picks it
---@field ignorePlayerFrame? boolean default true
---@field ignoreTargetFrame? boolean default true
---@field ignoreTargettargetFrame? boolean default true
---@field ignorePartyFrame? boolean default false
---@field ignorePartyTargetFrame? boolean default true
---@field ignoreFocusFrame? boolean default true
---@field ignoreRaidFrame? boolean default false
---@field playerFrames? string[]
---@field targetFrames? string[]
---@field targettargetFrames? string[]
---@field partyFrames? string[]
---@field partyTargetFrames? string[]
---@field focusFrames? string[]
---@field raidFrames? string[]
---@field ignoreFrames? string[]
---@field returnAll? false `true` returns every frame found instead of one

---@class LibGetFrame-1.0.AllOptions : LibGetFrame-1.0.Options
---@field returnAll true

---@alias LibGetFrame-1.0.Event
---| "GETFRAME_REFRESH" # the frames were scanned
---| "FRAME_UNIT_ADDED" # frame, unit
---| "FRAME_UNIT_UPDATE" # frame, unit, previousUnit
---| "FRAME_UNIT_REMOVED" # frame, unit

---@class LibGetFrame-1.0
---@field callbacks CallbackHandlerRegistry
local LibGetFrame = {}

---The frame showing `target`, from any of the unit frame addons the library knows.
---With `returnAll` in the options, every such frame, each as both key and value.
---@param target string? a unit, or the GUID or name of a group member
---@param opt? LibGetFrame-1.0.Options
---@return Frame?
---@overload fun(target: string?, opt: LibGetFrame-1.0.AllOptions): table<Frame, Frame>?
function LibGetFrame.GetUnitFrame(target, opt) end

---The same as `GetUnitFrame`, kept for compatibility.
---@param target string?
---@param opt? LibGetFrame-1.0.Options
---@return Frame?
---@overload fun(target: string?, opt: LibGetFrame-1.0.AllOptions): table<Frame, Frame>?
function LibGetFrame.GetFrame(target, opt) end

---The health bar of the unit's nameplate, or the nameplate itself.
---@param unit string?
---@return Frame?
function LibGetFrame.GetUnitNameplate(unit) end

---Look for unit frames again.
function LibGetFrame.ScanForUnitFrames() end

---@return LibGetFrame-1.0.Options
function LibGetFrame.getDefaultOptions() end

---@return string[]
function LibGetFrame.getDefaultFramePriorities() end

---@return string[]
function LibGetFrame.getDefaultPlayerFrames() end

---@return string[]
function LibGetFrame.getDefaultTargetFrames() end

---@return string[]
function LibGetFrame.getDefaultTargettargetFrames() end

---@return string[]
function LibGetFrame.getDefaultPartyFrames() end

---@return string[]
function LibGetFrame.getDefaultPartyTargetFrames() end

---@return string[]
function LibGetFrame.getDefaultFocusFrames() end

---@return string[]
function LibGetFrame.getDefaultRaidFrames() end

---@return false? alreadyRunning false when it was running already
function LibGetFrame.StartProfile() end

---@return false? notRunning false when it wasn't running
function LibGetFrame.StopProfile() end

---@return table
function LibGetFrame.GetProfileData() end

---@param target table|string what the callback is registered for: one per event
---@param eventname LibGetFrame-1.0.Event
---@param method? string|function a function, or the name of a method of `target`; default `eventname`
---@param arg? any passed before the event's own arguments
function LibGetFrame.RegisterCallback(target, eventname, method, arg) end

---@param target table|string
---@param eventname LibGetFrame-1.0.Event
function LibGetFrame.UnregisterCallback(target, eventname) end

---@param ... table|string
function LibGetFrame.UnregisterAllCallbacks(...) end
