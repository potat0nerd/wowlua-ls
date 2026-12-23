---@diagnostic disable: unused-local
-- Methods reached in ways that don't say which function is called.

UnusedFnRowMixin = {}
function UnusedFnRowMixin:CalledByHandler() end
function UnusedFnRowMixin:CalledByScript() end
function UnusedFnRowMixin:CalledOnBuiltRow() end
function UnusedFnRowMixin:CalledOnUnknown() end
function UnusedFnRowMixin:CalledByNothing() end

-- A frame a function builds and returns, held by a local of the file.
local panel
local function build(parent)
    local frame = CreateFrame("Frame", nil, parent)
    local row = CreateFrame("Frame", nil, frame, "UnusedFnRowTemplate")
    frame.Row = row
    return frame
end
print({ show = function(parent)
    if not panel then
        panel = build(parent)
        panel.Row:CalledOnBuiltRow()
    end
end })

-- A value nothing says the type of.
local function refresh(row) row:CalledOnUnknown() end
refresh(...)

-- `local name` then `function name()` defines the local, not a global.
do
    local forwardOne, forwardTwo
    function forwardOne() forwardTwo() end
    function forwardTwo() end
    forwardOne()
end

-- Called by its event's name: `handlers[event](handlers, ...)`.
UnusedFnHandlers = {}
function UnusedFnHandlers.PLAYER_LOGIN() end
function UnusedFnHandlers.NOT_AN_EVENT() end

-- Run by a macro.
function UnusedFnFromMacro() end
print({ macro = "/cast Blink\n/run UnusedFnFromMacro()" })
