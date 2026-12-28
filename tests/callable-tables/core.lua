---@diagnostic disable: unused-local, create-global
-- Tables this file makes callable with `setmetatable(t, { __call = … })`, in the ways
-- addons write it. user.lua calls each from another file.
local _, ns = ...

-- A field given its metatable by a statement of its own, `__call` one of its functions.
ns.Queue = {
    cache = {},
    Add = function(self, item) return 1 end,
}
setmetatable(ns.Queue, { __call = ns.Queue.Add })
local position = ns.Queue("a")
--    ^ hover: (local) position: number

-- A local given one before or after it is exported.
local Setup = {}
function Setup.Core(self) end
ns.Setup = setmetatable(Setup, { __call = function(self, name) return "x" end })
local section = ns.Setup("a")
--    ^ hover: (local) section: string

local Events = {}
function Events.Register(name) end
setmetatable(Events, { __call = function(self, event, ...) return true end })
ns.Events = Events

local Late = { size = 1 }
ns.Late = Late
setmetatable(Late, { __call = function(self) return 1 end })

-- Nested tables, and one with nothing else in it.
ns.Deep = { Sub = { cache = {} }, Plain = { cache = {} } }
setmetatable(ns.Deep.Sub, { __call = function(self) return "deep" end })
ns.Empty = {}
setmetatable(ns.Empty, { __call = function(self) return "empty" end })

-- Globals.
CallableGlobal = setmetatable({ a = 1 }, { __call = function(self) return "x" end })
CallableLater = { a = 1 }
setmetatable(CallableLater, { __call = function(self) return true end })

-- A metatable that's a table of its own, and one a function gives its argument.
local meta = {}
meta.__index = meta
function meta:__call(...) return 1 end
ns.Shared = setmetatable({ a = 1 }, meta)

function ns.MakeCallable(t)
    return setmetatable(t, { __call = function(self) return 1 end })
end
ns.Made = ns.MakeCallable({ a = 1 })

function ns.NewCallable()
    return setmetatable({ a = 1 }, { __call = function(self) return 1 end })
end
ns.Built = ns.NewCallable()

-- One another file gives its metatable (parts.lua).
ns.Split = { a = 1 }

-- Tables nothing makes callable.
ns.Plain = { a = 1 }
ns.PlainEmpty = {}
