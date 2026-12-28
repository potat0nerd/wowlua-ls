---@diagnostic disable: unused-local, create-global
-- Libraries whose file gives them members the scan can't see.

-- One handed to functions only run time knows.
EmbeddedParts = {}
EmbeddedParts[#EmbeddedParts + 1] = function(Widget)
    Widget.list = function() end
    function Widget:AddTag() end
end

local Widget, oldMinor = LibStub:NewLibrary("EmbeddedWidget-1.0", 1)
if not Widget then return end
function Widget:Own() end
--              ^ hover: (method) function EmbeddedWidget-1.0:Own()
for _, init in ipairs(EmbeddedParts) do
    init(Widget)
end

-- One handed to another library.
local Callbacks = LibStub:NewLibrary("EmbeddedCallbacks-1.0", 1)
if not Callbacks then return end
Callbacks.callbacks = LibStub("CallbackHandler-1.0"):New(Callbacks)

-- One given the entries of a table.
local Keyed = LibStub:NewLibrary("EmbeddedKeyed-1.0", 1)
if not Keyed then return end
function Keyed:Own() end
for name, member in pairs({ Mixed = 1 }) do Keyed[name] = member end

-- One kept where no scan follows it, and one passed on.
local box = { lib = LibStub:NewLibrary("EmbeddedBoxed-1.0", 1) }
function box.lib:FromBox() end
local function register(lib)
    function lib:FromParameter() end
    return lib
end
register(LibStub:NewLibrary("EmbeddedPassed-1.0", 1))
