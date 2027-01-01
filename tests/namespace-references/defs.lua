-- The tables an addon's files share, each bound to a table of this file's own: the
-- namespace, a local stored in one of its fields, a global.
local _, ns = ...

ns.limit = 10

function ns:Refresh()
    return self.limit
end

function ns:Reset()
    self:Refresh()
end

local Tools = {}
ns.Tools = Tools

function Tools:Build()
    return ns.limit
end

RefSharedLib = {}

function RefSharedLib:Refresh()
    return true
end

-- Its class is declared in meta.lua.
RefMetaLib = {}

function RefMetaLib:Refresh()
    return true
end
