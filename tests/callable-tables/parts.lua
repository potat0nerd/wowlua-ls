-- Gives a table core.lua builds its metatable, and has values that are called without
-- being a table written here. The addon's table is the second value of `...`, after
-- the locals this file sets beside it.
local easy, api, _, ns = newproxy(true), {}, ...

ns.Split.b = 1
setmetatable(ns.Split, { __call = function(self) return "split" end })
--               ^ hover: (field) Split: {\n  a: number,\n  b: number\n}\n\n__call(): string

-- A proxy: the call runs its metatable's `__call`, which the type doesn't show. Other
-- files add fields to it (user.lua), so its slot is a table there.
local easy_mt = getmetatable(easy)
function easy_mt:__call(event, ...) return event end
ns.Proxy, api.ready = easy, true

-- A `self` a method calls is whatever object the method runs on.
local Prototype = {}
function Prototype:Fire(...)
    return self(...)
end
function Prototype:Copy()
    return setmetatable({}, { __index = self, __call = self.Fire })
end
ns.Prototype = Prototype
