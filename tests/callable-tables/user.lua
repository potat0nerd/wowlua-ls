---@diagnostic disable: unused-local
-- Calls the tables core.lua and parts.lua make callable, as their own files do.
local _, ns = ...

local queued = ns.Queue("a")
--    ^ hover: (local) queued: number
--                ^ hover: (field) Queue: {\n  Add: fun(self, item),\n  cache: table\n}\n\n__call(item): number
local setup = ns.Setup("a")
--    ^ hover: (local) setup: string
local event = ns.Events("EVENT", 1, 2)
--    ^ hover: (local) event: true
--               ^ hover: (field) Events: {\n  Register: fun(name)\n}\n\n__call(event, ...): true
local late = ns.Late()
--    ^ hover: (local) late: number
local deep = ns.Deep.Sub()
--    ^ hover: (local) deep: string
local empty = ns.Empty()
--    ^ hover: (local) empty: string
--               ^ hover: (field) Empty: table\n\n__call(): string
local global = CallableGlobal()
--    ^ hover: (local) global: string
local later = CallableLater()
--    ^ hover: (local) later: true
local shared = ns.Shared()
--    ^ hover: (local) shared: number
local split = ns.Split()
--    ^ hover: (local) split: string

-- What a function makes of the table it's passed isn't known here, and one a
-- function builds and returns keeps its call.
ns.Made()
local built = ns.Built()
--    ^ hover: (local) built: number

local Proxy = ns.Proxy
function Proxy:PLAYER_LOGIN() end
Proxy("PLAYER_LOGIN")

ns.Plain()
-- ^ diag: cannot-call
ns.PlainEmpty()
-- ^ diag: cannot-call
ns.Deep.Plain()
--      ^ diag: cannot-call
