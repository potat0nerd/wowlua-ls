---@diagnostic disable: unused-local, unused-function
-- Creates a global other files ask for.
local function copy(value) return value end
if not _G.UntypedCopy then _G.UntypedCopy = copy end
UntypedRegistry = UntypedRegistry or {}
UntypedRegistry.count = 0

-- A module whose functions look things up.
local _, ns = ...
local cache = {}
function ns.Store(id) cache[id] = { name = "x" } end
function ns.Find(id) return cache[id] end
function ns.Copy(id) return cache[id] and CopyTable(cache[id]) end

ns.Options = { timer = { enabled = true } }

-- Globals another file asks for before using them.
UntypedSettings = { scale = 1 }
CreateFrame("Frame"):SetScript("OnEvent", function() UntypedNotes = { text = "x" } end)
