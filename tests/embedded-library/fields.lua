-- Libraries kept in a field of the addon's namespace.
local _, ns = ...
ns.library = LibStub:NewLibrary("EmbeddedField-1.0", 1)
if not ns.library then return end
function ns.library:FromField() end
ns.library.count = 1
local library = ns.library
function library:FromAlias() return self.count end
--               ^ hover: (method) function EmbeddedField-1.0:FromAlias()\n  -> number

-- One of two targets, which the scan of fields does not follow.
local oldMinor
ns.second, oldMinor = LibStub:NewLibrary("EmbeddedSecond-1.0", 1)
if not ns.second then return oldMinor end
function ns.second:Own() end
