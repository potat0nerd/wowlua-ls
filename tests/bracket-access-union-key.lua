---@diagnostic disable: unused-local
---@class BItem
---@field name string

---@class BStash
---@field gems BItem[]
---@field ores BItem[]
---@field herbs BItem[]

---@type BStash
local stash = {}

---@return "gems" | "ores" | "herbs"
local function getCategory()
    return "gems"
end

-- Literal key: resolves to annotated field type
local litResult = stash["gems"]
--       ^ hover: (local) litResult: BItem[]  def: local

-- Dynamic key with string literal union: resolves via key-aware field lookup
-- All literals match defined fields, so result is non-nil.
local dynResult = stash[getCategory()]
--       ^ hover: (local) dynResult: BItem[]  def: local

-- Anonymous table with same-typed fields: all keys match, no nil
local bag = {
    slot1 = {},
    slot2 = {},
    slot3 = {},
}
---@return "slot1" | "slot2" | "slot3"
local function getSlot()
    return "slot1"
end
local item = bag[getSlot()]
--    ^ hover: (local) item: table  def: local

-- Key union where some literals don't match a field: still non-nil since
-- a string literal union key implies the table is designed for those keys.
---@return "gems" | "ores" | "herbs" | "unknown"
local function getMaybeCategory()
    return "gems"
end
local maybeResult = stash[getMaybeCategory()]
--       ^ hover: (local) maybeResult: BItem[]  def: local

-- A string written out in the key picks its entry too, also one of two.
local limits = { low = 1, high = 2, unit = "yards" }
local isLow = getSlot() == "slot1"
local limit = limits[isLow and "low" or "high"]
--    ^ hover: (local) limit: number  def: local
local limitOrUnit = limits[(isLow and "low") or "unit"]
--    ^ hover: (local) limitOrUnit: number | string  def: local

-- One the table doesn't name isn't any of the others: another file may write it.
local sizes = { low = 1, high = 2 }
local unnamed = sizes["medium"]
--    ^ hover: (local) unnamed: any  def: local
local unnamedEither = sizes[isLow and "lowest" or "highest"]
--    ^ hover: (local) unnamedEither: any  def: local

-- A key that may be any string reads any of them, or nothing.
---@return string
local function getName()
    return "low"
end
local named = sizes[getName()]
--    ^ hover: (local) named: number?  def: local
local namedOrLow = sizes[isLow and "low" or getName()]
--    ^ hover: (local) namedOrLow: number?  def: local
