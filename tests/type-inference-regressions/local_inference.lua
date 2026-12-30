-- Generalized regression tests for type inference, narrowing, nilability,
-- stub overlays, annotation parsing, and sequential table shapes.

-- 1.1: BracketAccess equality guard (`row[field] == target`) must not clobber
-- `row`'s own type narrowing.
---@class RegRow
---@field id number
---@field label string

---@param row RegRow?
---@param key string
---@param target string
local function checkBracketEq(row, key, target)
    if row == nil then return end
    if row[key] == target then
        local _lbl = row.label
        --    ^ hover: (local) _lbl: string
    end
end
checkBracketEq(nil, "label", "x")

-- 1.3: `if` branch lowers before `else` branch so union order matches source.
---@param flag boolean
local function branchOrder(flag)
    local res
    if flag then
        res = 1
    else
        res = "fallback"
    end
    local _out = res
    --    ^ hover: (local) _out: number | string
end
branchOrder(true)

-- 1.4: Uninitialized `local x` retains `nil` across partial `if` branches and
-- propagates `may_miss_element` through `BranchMerge`, while `if true` stays non-nil.
---@param flag boolean
---@param list string[]
local function uninitBranches(flag, list)
    local maybeNum
    if flag then
        maybeNum = 42
    end
    local _m = maybeNum
    --    ^ hover: (local) _m: number?

    local maybeElem
    if flag then
        maybeElem = list[1]
    else
        maybeElem = list[2]
    end
    if maybeElem ~= nil then
        local _e = maybeElem
        --    ^ hover: (local) _e: string
    end
end
uninitBranches(true, {})

-- 1.5: Closed local table indexed by string-literal union includes `nil` when
-- a union member is missing from the table, and omits `nil` when all exist.
local closedMap = { alpha = 10, beta = 20 }
---@param partialKey "alpha" | "beta" | "gamma"
---@param exactKey "alpha" | "beta"
local function lookupClosed(partialKey, exactKey)
    local partialVal = closedMap[partialKey]
    --    ^ hover: (local) partialVal: number?
    local exactVal = closedMap[exactKey]
    --    ^ hover: (local) exactVal: number
    return partialVal, exactVal
end
lookupClosed("alpha", "beta")

-- 1.6: File-local overlay write on a plain `Frame` must not leak onto an
-- unrelated `Frame` subclass.
---@class CustomPanel: Frame
---@field panelTitle string

---@param plain Frame
---@param panel CustomPanel
local function overlayIsolation(plain, panel)
    plain.ephemeralTag = true
    local _ok = plain.ephemeralTag
    --    ^ hover: (local) _ok: boolean
    local _bad = panel.ephemeralTag
    --                 ^ diag: undefined-field
end
overlayIsolation(CreateFrame("Frame"), CreateFrame("Frame") --[[@as CustomPanel]])

-- 1.7: Whitespace between generic base type and `<...>` parses properly.
---@type table <string, number>
local spacedTable = {}
local _sv = spacedTable["key"]
--    ^ hover: (local) _sv: number

-- 1.8: `items[1] and items[1].name` preserves `nil` when `items[1]` may miss.
---@class RegItem
---@field name string

---@param items RegItem[]
local function andMayMiss(items)
    local firstName = items[1] and items[1].name
    --    ^ hover: (local) firstName: string?
    return firstName
end
andMayMiss({})

-- 1.9: Sequential `cfg.section = {}; cfg.section.enabled = false` populates
-- the constructor so it satisfies a declared `TableShape` field.
---@class RegConfig
---@field section { enabled: boolean, count: number }

---@param cfg RegConfig
local function initConfig(cfg)
    cfg.section = {}
    cfg.section.enabled = false
    cfg.section.count = 3
end
initConfig({ section = { enabled = true, count = 0 } })

-- 1.2: Methods defined directly on a class inherit unannotated parameter types
-- from the class's own `@field` function declaration (matching positionally,
-- respecting explicit `@param` overrides, optional params, generic class type
-- params, and repeated branch definitions).
---@class OwnFieldMethod
---@field Run fun(self: OwnFieldMethod, count: number)
---@field Rename fun(self: OwnFieldMethod, count: number, tag?: string)
---@field Override fun(self: OwnFieldMethod, count: number, label: string)
---@field Branch fun(self: OwnFieldMethod, value: number)
local OwnFieldMethod = {}

function OwnFieldMethod:Run(count)
    local _c = count
    --    ^ hover: (local) _c: number
    return count
end
local _runRes = OwnFieldMethod:Run(5)
--    ^ hover: (local) _runRes: number
OwnFieldMethod:Run("bad")
--                 ^ diag: type-mismatch
OwnFieldMethod:Run()
-- ^ diag: missing-parameter

function OwnFieldMethod:Rename(n, suffix)
    local _n, _s = n, suffix
    --    ^ hover: (local) _n: number
    --        ^ hover: (local) _s: string?
    return _n, _s
end
OwnFieldMethod:Rename(1)

---@param count string
function OwnFieldMethod:Override(count, label)
    local _c, _l = count, label
    --    ^ hover: (local) _c: string
    --        ^ hover: (local) _l: string
    return _c, _l
end

---@param flag boolean
local function defineBranch(flag)
    if flag then
        function OwnFieldMethod:Branch(value)
            local _v1 = value
            --    ^ hover: (local) _v1: number
            return _v1
        end
    else
        function OwnFieldMethod:Branch(value)
            local _v2 = value
            --    ^ hover: (local) _v2: number
            return _v2
        end
    end
end
defineBranch(true)

---@class OwnFieldBox<T>
---@field Identity fun(self: OwnFieldBox<T>, item: T): T
local OwnFieldBox = {}
function OwnFieldBox:Identity(item)
    local _x = item
    --    ^ hover: (local) _x: T
    return _x
end
