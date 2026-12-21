---@diagnostic disable: unused-local, empty-block, unused-function, unreachable-code
-- `secret-any`: a value typed `any` may hold a secret, so it needs a guard.

---@param v any
local function operations(v)
    local sum = v + 1
    --          ^ diag: secret-any ~`v` is typed `any` and may be secret; arithmetic
end

---@param v any
local function comparison(v)
    if v == nil then return end
    if v ~= nil then print(v) end
    if v == 5 then return end
    -- ^ diag: secret-any
end

---@param v any
local function condition(v)
    if v then print("set") end
    -- ^ diag: secret-any
end

---@param v any
local function length(v) return #v end
--                              ^ diag: secret-any

---@param v any
local function index(v)
    -- Once per chain: reading `v` is what errors first. What was read is a value of
    -- its own.
    local deep = v.first.second
    --           ^ diag: secret-any
    if deep == 1 then return end
    -- ^ diag: secret-any ~`deep` is typed `any`
end

---@param v any
local function key(v)
    local t = {}
    t[v] = true
    --^ diag: secret-any
end

---@param v any
local function argument(v) return UnitExists(v) end
--                                           ^ diag: secret-any ~`UnitExists` does not accept

-- `type()` answers for a secret too, so it proves nothing.
---@param v any
local function typeChecked(v)
    if type(v) == "number" then
        return v + 1
        --     ^ diag: secret-any
    end
end

-- One report per value: the first use is where it errors.
---@param v any
local function folded(v)
    local a = v + 1
    --        ^ diag: secret-any ~(and 2 more uses below)
    local b = v + 2
    return v == 3
end

-- Copying it doesn't make it readable; `any` hides what a known secret is.
---@type any
local hidden = UnitHealth("target")
local copy = hidden
print(copy == 1)
--    ^ diag: secret-any

-- ── Guarded ──

---@param v any
---@param other any
local function guarded(v, other)
    if canaccessvalue(v) then
        print(v + 1, v == 2, v.name, #v)
        local held = v
        if held then print(held == 1) end
    end
    if issecretvalue(other) then return end
    if other == 1 or other.field == nil then return end
    -- A table can be readable while a field of it isn't.
    print(other.field + 1)
    --    ^ diag: secret-any ~`other.field` is typed `any`
end

---@param v any
local function chained(v)
    if canaccessvalue(v) and v == 1 then return 1 end
    local safe = canaccessvalue(v) and v or 0
    return safe + 1
end

---@class AnyHolder
---@field value any
---@field count number

---@param holder AnyHolder
local function field(holder)
    if canaccessvalue(holder.value) then
        return holder.value + 1
    end
    print(holder.count + 1)
    return holder.value + 1
    --     ^ diag: secret-any ~`holder.value` is typed `any`
end

-- Replaced by a plain value wherever it was secret.
---@param v any
local function replaced(v)
    if not canaccessvalue(v) then v = 0 end
    return v + 1
end

-- A type says what it is: only `any` is in doubt.
---@param n number
---@param callback any
local function typed(n, callback)
    callback()
    return n + 1
end

-- No secrets on the Classic clients.
if WOW_PROJECT_ID == WOW_PROJECT_CLASSIC then
    print(hidden == 1)
end

-- ── Parameters without an annotation ──

-- The `number` the body's use suggests for `v` isn't a declaration.
local function guessed(v)
    return v + 1
    --     ^ diag: secret-any ~`v` has no declared type and may be secret; arithmetic
end

local function untyped(v)
    if v == nil then return end
    if v == 5 then return end
    -- ^ diag: secret-any ~`v` has no declared type
end

local function untypedTest(v) if v then return 1 end end
--                               ^ diag: secret-any

local function untypedLength(v) return #v end
--                                     ^ diag: secret-any

local function untypedArgument(v) return UnitExists(v) end
--                                                  ^ diag: secret-any

local function untypedMethod(v) return v:upper() end
--                                     ^ diag: secret-any

local function untypedKey(v)
    local t = {}
    t[v] = true
    --^ diag: secret-any
end

local function untypedCopy(v)
    local x = v
    if type(x) == "number" then
        return x * 2
        --     ^ diag: secret-any
    end
end

local function variadic(...)
    local a = ...
    return a == 1
    --     ^ diag: secret-any ~`a` has no declared type
end

local function untypedFields(v)
    if not canaccessvalue(v) then return end
    local name = v.name
    if name == 1 then return end
    -- ^ diag: secret-any ~`name` has no declared type
    return v.count + 1
    --     ^ diag: secret-any ~`v.count` has no declared type
end

local function untypedGuarded(v, w)
    if issecretvalue(v) or not canaccessvalue(w) then return end
    if v then return v + 1, v == w, #w, w:upper() end
end

-- What the caller declares is what it is.
local frame = CreateFrame("Frame")
frame:SetScript("OnUpdate", function(self, elapsed)
    if self.shown then return end
    print(elapsed + 1)
end)

---@param n number
local function annotated(n) return n + 1 end

-- A value of unknown type that no parameter brought in.
local function unrelated()
    local t = {}
    local missing = t.missing
    return missing == 1
end

-- ── Elements ──

-- A readable table can hold secret elements, whichever way they are read.
---@param list any
---@param slot any
local function elements(list, slot)
    if issecretvalue(list) or issecretvalue(slot) then return end
    if list[1] == true then return end
    -- ^ diag: secret-any ~`list[1]` is typed `any` and may be secret; comparing
    if list[slot] == 1 then return end
    -- ^ diag: secret-any
    if list["two words"] == 1 then return end
    -- ^ diag: secret-any
    if list[2] then return end
    -- ^ diag: secret-any ~`list[2]` is typed `any`
    if list[3].id == nil then return end
    -- ^ diag: secret-any ~`list[3]` is typed `any` and may be secret; indexing
    if issecretvalue(list[4]) then return end
    return list[4] == 1
end

---@param list any?
local function optionalElements(list)
    if list == nil or issecretvalue(list) then return end
    return list[1] == 1
    --     ^ diag: secret-any ~`list[1]`
end

---@param object any
local function results(object)
    if issecretvalue(object) then return end
    local id = object:GetID()
    return id == 1
    --     ^ diag: secret-any ~`id` is typed `any`
end

-- The annotation says what the local holds.
local function declaredLocal(v)
    if not canaccessvalue(v) then return end
    ---@type number
    local count = v.count
    return count == 1
end

---@param object any
local function written(object)
    object.shown = true
    --^ diag: secret-any ~`object` is typed `any` and may be secret; indexing
end

---@param list any
local function loop(list)
    if not canaccessvalue(list) then return end
    for id, value in pairs(list) do
        -- A key is never secret.
        if id == 1 then print("first") end
        if value == 1 then print("one") end
        -- ^ diag: secret-any ~`value` is typed `any`
        if canaccessvalue(value) and value == 2 then print("two") end
    end
end

---@param v any
---@param w any
local function comparedGuards(v, w)
    if canaccessvalue(v) == true then print(v == 1) end
    if issecretvalue(v) == false then print(v == 1) end
    if issecretvalue(v) ~= true and v == 1 then return end
    if canaccessvalue(w) == false then return end
    return w == 1
end

---@param holder AnyHolder
local function writesField(holder)
    holder.value.x = 1
    --^ diag: secret-any ~`holder.value` is typed `any`
end

-- A declared local holds its type whatever is assigned to it.
---@param ... any
local function assignedDeclared(...)
    ---@type number
    local count
    local _, other
    _, count, other = ...
    if count > 1 then return end
    return other > 1
    --     ^ diag: secret-any
end

---@param t table
local function bareTable(t)
    for _, v in pairs(t) do
        print(v + 1)
--            ^ diag: secret-any
    end
    print(t.value + 1)
--        ^ diag: secret-any
    print(t[1] + 1)
--        ^ diag: secret-any
end
