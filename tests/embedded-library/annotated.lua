---@diagnostic disable: unused-local
-- A library whose local is annotated with a class of another name than the library's:
-- it's the same object under either.
---@class EmbeddedAura
local lib, oldMinor = LibStub:NewLibrary("EmbeddedAura-1.0", 1)
if not lib then return end

---@param unit string
function lib:Track(unit) return unit end
lib.version = 5

-- A class naming the library's own as its parent.
---@class EmbeddedLoop : EmbeddedLoop-1.0
local loop = LibStub:NewLibrary("EmbeddedLoop-1.0", 1)
if not loop then return end
function loop:Run() end
loop:Jump()
--   ^ diag: undefined-field
