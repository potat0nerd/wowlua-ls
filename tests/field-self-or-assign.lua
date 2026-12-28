---@diagnostic disable: unused-local
-- A field seeded `nil` in a module table and later written through its own
-- value (`t.f = t.f or Create()`) resolves to the callee's return type: the
-- field's in-progress write is a cycle, not an unresolvable value that widens
-- the field to `any`. Covers a field that is read back and one nothing reads
-- (only the fixpoint resolves that write — the query-time resolver cannot
-- break its self-cycle), across the cache clear a later backward-inferred
-- parameter triggers.

---@class Query
---@field Run fun(self: Query): number
local Query = {}

---@return Query
local function CreateQuery()
    return Query
end

local private = {
    read = nil,
    unread = nil,
}

function private.GetRead()
    private.read = private.read or CreateQuery()
    --      ^ hover: (field) read: Query
    return private.read
end

function private.Init()
    private.unread = private.unread or CreateQuery()
    --      ^ hover: (field) unread: Query
end

-- An unannotated parameter inferred from its use makes the fixpoint's fallback
-- branch clear the expression cache; the field writes are re-seeded after it.
function private.Bump(n)
    return n + 1
end

local q = private.GetRead()
--    ^ hover: (local) q: Query

_G.useSelfOrAssign = { private, q }

-- ── A local holding `saved or {}`, filled in and stored back ──

---@class SwatchHolder
---@field color {r: number, g: number, b: number}?
local SwatchHolder = {}

function SwatchHolder:Fill()
    local c = self.color or {}
    c.r = 1
    c.g = 2
    c.b = 3
    self.color = c
end

---@return number, number, number
local function readColor() return 1, 2, 3 end

function SwatchHolder:FillFromCall()
    local c = self.color or {}
    c.r, c.g, c.b = readColor()
    self.color = c
end

-- The new table still lacks what nothing wrote.
function SwatchHolder:FillPartly()
    local c = self.color or {}
    c.r = 1
    self.color = c
--               ^ diag: field-type-mismatch
end

-- ── A field written an untyped value and cleared with nil isn't just nil ──

local Picker = {}
function Picker:Setup(callback) self.callback = callback end
function Picker:Clear() self.callback = nil end
function Picker:Pick() self.callback(1) end

-- One only cleared holds what something out of sight gave it, as a function removed
-- after its one call does.
local Cleared = {}
function Cleared:Clear() self.callback = nil end
function Cleared:Pick() self.callback(1) end

local unset = nil
unset(1)
-- ^ diag: cannot-call
