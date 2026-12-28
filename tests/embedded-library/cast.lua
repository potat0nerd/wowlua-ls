---@diagnostic disable: unused-local, create-global
-- A library a file-level `@cast` types.
---@class embeddedkit
---@field Declared fun(self: embeddedkit, x: number): string
---@field saved table

local major, minor = "EmbeddedKit-1.0", 7
local Kit, oldMinor = LibStub:NewLibrary(major, minor)
if not Kit then return end
_G["EmbeddedKit"] = Kit

---@cast Kit embeddedkit

local kit = Kit
kit.Schedules = {}
--  ^ diag: inject-field
function Kit:Own() end
Kit:Declared("x")
--           ^ diag: type-mismatch
