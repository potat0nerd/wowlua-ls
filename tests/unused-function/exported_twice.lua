-- A local table exported to two fields is one table: a function called through
-- one of them is used, and one never called is reported once, not taken for a
-- method two tables define.
local _, ns = ...

local Exported = {}
function Exported.Init() return 1 end
function Exported:NeverCalled() end
ns.Exported = Exported
ns.registry = { exported = Exported }

-- A local function assigned to two fields is likewise one function: calling
-- either alias counts as using it, and calling neither reports it once.
local function aliasedFirst(...) return ... end
ns.aliasedFirst = aliasedFirst
ns.AliasedFirst = aliasedFirst

local function aliasedSecond(...) return ... end
ns.aliasedSecond = aliasedSecond
ns.AliasedSecond = aliasedSecond

local function aliasedUnused(...) return ... end
ns.aliasedUnused = aliasedUnused
ns.AliasedUnused = aliasedUnused
