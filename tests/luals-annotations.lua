---@diagnostic disable: unused-local, unused-function
-- LuaLS-compatible annotation forms that wowlua_ls now accepts silently:
--   1. comma-separated multi-return `@return T1, T2`
--   2. `[T, T]` tuple type syntax
--   3. `?T` prefix-optional shorthand
--   4. multi-target `@type T1, T2`
-- None of these should produce a diagnostic or hint.

local function _consume(...) end

-- ══════════════════════════════════════════════════════════════════════════
-- 1. Comma-separated `@return T1, T2` (LuaLS multi-return on one line)
-- ══════════════════════════════════════════════════════════════════════════

-- Two bare types
---@return string, boolean
local function two() return "x", true end
_consume(two)

two()
-- ^ sig: fun(): string, boolean

local a1, b1 = two()
local _ = a1
--        ^ hover: (local) a1: string
local _ = b1
--        ^ hover: (local) b1: boolean

-- Three bare types
---@return number, string, boolean
local function three() return 1, "x", true end
local x3, y3, z3 = three()
local _ = x3
--        ^ hover: (local) x3: number
local _ = z3
--        ^ hover: (local) z3: boolean

-- Array type as a segment (`string[]` keeps its `[]` together)
---@return string[], number
local function arrAndNum() return {}, 1 end
local arr, n = arrAndNum()
local _ = arr
--        ^ hover: (local) arr: string[]
local _ = n
--        ^ hover: (local) n: number

-- Per-segment names
---@return string text, number count
local function named() return "x", 1 end
local t, c = named()
local _ = t
--        ^ hover: (local) t: string
local _ = c
--        ^ hover: (local) c: number

-- Optional segment (`number?` mid-list)
---@return number?, string
local function optFirst() return nil, "x" end
local of1, of2 = optFirst()
local _ = of1
--        ^ hover: (local) of1: number?
local _ = of2
--        ^ hover: (local) of2: string

-- Trailing `# description` after the last type
---@return number, string # the pair
local function withDesc() return 1, "x" end
local wd1, wd2 = withDesc()
local _ = wd1
--        ^ hover: (local) wd1: number
local _ = wd2
--        ^ hover: (local) wd2: string

-- Returning exactly the annotated arity is balanced (no redundant-return-value,
-- no unbalanced-assignments).
---@return number, number
local function pair() return 1, 2 end
local pa, pb = pair()
_consume(pa, pb)

-- ── Disambiguation: a comma inside a DESCRIPTION is not a type separator ──

-- `<type> <name> <description-with-comma>` stays a SINGLE return. The second
-- "type" is description text, so there must be no undefined-doc-name and only
-- one return value.
---@return number red Red color, from 0 to 1
local function single1() return 1 end
local s1 = single1()
local _ = s1
--        ^ hover: (local) s1: number

-- Description with a comma after a backtick'd word also stays single.
---@return boolean ok `true` if set, `false` otherwise
local function single2() return true end
local s2 = single2()
local _ = s2
--        ^ hover: (local) s2: boolean

-- Parenthesized tuple form is unaffected (commas are inside `()`).
---@return (number a, string b)
local function tup() return 1, "x" end
local tu1, tu2 = tup()
local _ = tu1
--        ^ hover: (local) tu1: number
local _ = tu2
--        ^ hover: (local) tu2: string

-- ══════════════════════════════════════════════════════════════════════════
-- 2. `[T, T]` tuple type syntax (lowers to { [1]: T1, [2]: T2, ... })
-- ══════════════════════════════════════════════════════════════════════════

---@class Tup
---@field size [number, number]
---@field coords [number, number, number, number]
---@field mixed [string, number]

---@type Tup
local inst

local e1 = inst.size[1]
local _ = e1
--        ^ hover: (local) e1: number

local e2 = inst.coords[3]
local _ = e2
--        ^ hover: (local) e2: number

-- Distinct element types in a heterogeneous tuple
local m1 = inst.mixed[1]
local _ = m1
--        ^ hover: (local) m1: string
local m2 = inst.mixed[2]
local _ = m2
--        ^ hover: (local) m2: number

-- Tuple as a local `@type` and as a `@param`
---@type [string, number]
local pairLocal
local pl1 = pairLocal[1]
local _ = pl1
--        ^ hover: (local) pl1: string

---@param p [number, number]
local function takesTuple(p)
    return p[2]
end
_consume(takesTuple)

-- ══════════════════════════════════════════════════════════════════════════
-- 3. `?T` prefix-optional shorthand (treated as optional `T`)
-- ══════════════════════════════════════════════════════════════════════════

-- Prefix-optional param: calling without it is fine (no missing-parameter).
---@param x number
---@param y ?number
local function pre(x, y) return x end
pre(1)
-- ^ sig: fun(x: number, y: number?): number

-- The canonical suffix form still works and renders identically.
---@param x number
---@param y number?
local function suf(x, y) return x end
suf(1)
-- ^ sig: fun(x: number, y: number?): number

-- Name-optional form (`y?`) is also unaffected (renders as `y?: number`,
-- distinct from the type-optional `y: number?` above).
---@param x number
---@param y? number
local function nameOpt(x, y) return x end
nameOpt(1)
--     ^ sig: fun(x: number, y?: number): number

-- Prefix-optional `@type` is nilable.
---@type ?boolean
local maybeBool
local _ = maybeBool
--        ^ hover: (local) maybeBool: boolean?

-- Prefix-optional `@field`.
---@class HasOpt
---@field tag ?string

---@type HasOpt
local ho
local hotag = ho.tag
local _ = hotag
--        ^ hover: (local) hotag: string?

-- Prefix-optional return.
---@return ?number
local function preRet() return nil end
local pr = preRet()
local _ = pr
--        ^ hover: (local) pr: number?

-- `@type` with a trailing LuaCATS `# description` parses the type, not the note.
---@type table<number, number[]> # [challengeMapID] = portalSpellIDs
local described = nil
local _ = described
--        ^ hover: (local) described: table<number, number[]>

-- ══════════════════════════════════════════════════════════════════════════
-- 4. Multi-target `@type T1, T2` (types each target positionally)
-- ══════════════════════════════════════════════════════════════════════════

local function untypedPair() return nil, nil end

---@type number, string?
local pairNum, pairStr = untypedPair()
local _ = pairNum
--        ^ hover: (local) pairNum: number
local _ = pairStr
--        ^ hover: (local) pairStr: string?

-- Forward declarations, with the list continuing across nested commas.
---@type table<string, number>, string[], boolean # note, with a comma
local fwdMap, fwdTup, fwdFlag
local _ = fwdMap
--        ^ hover: (local) fwdMap: table<string, number>
local _ = fwdTup
--        ^ hover: (local) fwdTup: string[]
local _ = fwdFlag
--        ^ hover: (local) fwdFlag: boolean

-- A `fun()` return list is part of one type, not a second target.
---@type fun(): string, number
local pairFn, notTyped
local fnStr, fnNum = pairFn()
local _ = fnNum
--        ^ hover: (local) fnNum: number
local _ = notTyped
--        ^ hover: (local) notTyped: ?

-- A same-line trailing list types the names the same way.
local trailC, trailD ---@type string?, number?
local _ = trailC
--        ^ hover: (local) trailC: string?
local _ = trailD
--        ^ hover: (local) trailD: number?

local trailE, trailF = untypedPair() ---@type number, boolean
local _ = trailE
--        ^ hover: (local) trailE: number
local _ = trailF
--        ^ hover: (local) trailF: boolean

local trailG, trailH = nil, nil ---@type string, number
local _ = trailG
--        ^ hover: (local) trailG: string
local _ = trailH
--        ^ hover: (local) trailH: number

local addonName, addonLocals = ... ---@type string, table<string, number>
local _ = addonLocals
--        ^ hover: (local) addonLocals: table<string, number>

-- Field targets, including those past the last expression of a multi-return call.
local fields = {}
---@type number, string
fields.a, fields.b = nil, nil
local _ = fields.b
--               ^ hover: (field) b: string
---@type number, string
fields.c, fields.d = untypedPair()
local _ = fields.d
--               ^ hover: (field) d: string
fields.e, fields.f = untypedPair() ---@type boolean, number
local _ = fields.f
--               ^ hover: (field) f: number

-- ── `@type` on a plain reassignment types the variable from there ──

do
    ---@type any
    local library
    local function show(...) end
    local laterTyped
    ---@type string[]
    laterTyped = library.list
    show(laterTyped)
    --    ^ hover: (local) laterTyped: string[]

    local firstOfTwo, secondOfTwo
    ---@type number, string
    firstOfTwo, secondOfTwo = library.pair()
    show(firstOfTwo)
    --    ^ hover: (local) firstOfTwo: number
    show(secondOfTwo)
    --    ^ hover: (local) secondOfTwo: string
end

-- Annotations above `return function(...)` type the returned function.
local function makeHandler()
    ---@param count number
    ---@return string
    return function(count)
        --          ^ hover: (param) count: number
        return count .. "!"
    end
end
local handlerText = makeHandler()(1)
--    ^ hover: (local) handlerText: string

-- With several functions returned it isn't clear which one they describe.
local function makeHandlers()
    return function(count)
        --          ^ hover: (param) count: ?
        return count
    end, function(count) return count end
end
makeHandlers()

-- A parameter whose alias allows nil may be left out, as a `T|nil` one may.
---@alias LooseValue string|number|nil
---@param label string
---@param value LooseValue
local function showLoose(label, value) return label, value end
showLoose("a")
showLoose()
-- ^ diag: missing-parameter

-- A list is a class with an index signature its elements fit.
---@class MenuEntry
---@field text string
---@field onclick (fun())?
---@class MenuEntries
---@field [number] MenuEntry
---@param entries MenuEntries
local function showMenu(entries) return entries end
local menuEntries = {}
menuEntries[#menuEntries + 1] = { text = "a" }
showMenu(menuEntries)
local badEntries = {}
badEntries[#badEntries + 1] = { text = 1 }
showMenu(badEntries)
--       ^ diag: type-mismatch

-- A function that builds its value once and keeps it in a local: the first
-- `return` is typed only after the last one, and the call waits for both.
local keptTable
local function getKept()
    if keptTable ~= nil then return keptTable end
    local made = { count = 1 }
    keptTable = made
    return made
end
local kept = getKept()
local keptCount = kept.count
--    ^ hover: (local) keptCount: number

-- A local declared `---@type T` stays `T` when a value of no known type is
-- assigned to it.
---@return any
local function readAnything() return nil end
---@param ... any
local function readDeclared(...)
    local _
    ---@type number
    local seconds
    _, seconds = ...
    local later = seconds + 1
--        ^ hover: (local) later: number
--                ^ hover: (local) seconds: number

    ---@type table
    local node = {}
    for i = 1, 3 do
        node = node[i]
    end

    ---@type string?
    local title
    title = readAnything()
    if title ~= nil then later = #title end
--                                ^ hover: (local) title: string

    ---@type number
    local total = 0
    total = "nine"
--          ^ diag: assign-type-mismatch
    return total
end
readDeclared()
