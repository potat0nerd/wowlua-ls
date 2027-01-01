local _, ns = ...

ns.title = "Shared"
ns:Refresh()
ns.Tools:Build()
RefSharedLib:Refresh()

local Tools = ns.Tools
Tools:Build()

-- The same names on a table no other file reaches.
local own = { limit = 1 }

function own:Refresh()
    return self.limit
end

function own:Build()
    return self:Refresh()
end

own:Build()
RefMetaLib:Refresh()
