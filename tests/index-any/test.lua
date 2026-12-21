---@diagnostic disable: unused-local, unused-function, inject-field
-- `index-any`: a value nothing says is a table needs a `type()` check to be indexed.

---@param v any
local function notSecret(v)
    if issecretvalue(v) then return end
    if v["a"] ~= nil then print("hi") end
    -- ^ diag: index-any ~`v` is typed `any` and may not be a table; indexing it errors then; check `type(v) == "table"`
end

---@param v any
local function field(v) return v.a end
--                             ^ diag: index-any

---@param v any
local function element(v) return v[1] end
--                               ^ diag: index-any

---@param v any
local function method(v) return v:Get() end
--                              ^ diag: index-any ~`v` is typed `any` and may not be a table or string; calling a method on it errors then; check `type(v)` or

---@param v any
local function write(v)
    v.a = 1
    --^ diag: index-any
end

---@param v any
local function writeElement(v)
    v[1].b = 1
    --^ diag: index-any
end

-- A truth test only rules out nil.
---@param v any
local function truthy(v)
    if v then return v.a end
    --               ^ diag: index-any
end

---@param v any
local function defaulted(v)
    v = v or {}
    return v.a
    --     ^ diag: index-any
end

-- Once per value.
---@param v any
local function folded(v)
    local a = v.a
    --        ^ diag: index-any ~(and 1 more use below)
    return v.b
end

-- Once per chain, at its first unproven value.
---@param v any
local function chain(v)
    local a = v.a.b
    --        ^ diag: index-any ~`v` is typed `any`
    if type(v) ~= "table" then return end
    return v.c.d
    --     ^ diag: index-any ~`v.c` is typed `any`
end

local function undeclared(v) return v.a end
--                                  ^ diag: index-any ~`v` has no declared type

-- ── Checked ──

---@param v any
local function checked(v)
    if type(v) == "table" then
        local a = v.a
        v.b = v[1]
        v:Get()
    end
    return type(v) == "table" and v.a
end

---@param v any
local function earlyExit(v)
    if type(v) ~= "table" then return end
    return v.a
end

---@param v any
local function asserted(v)
    assert(type(v) == "table")
    return v.a
end

local function undeclaredChecked(v)
    if type(v) ~= "table" then return end
    return v.a
end

---@param v any
local function fieldChecked(v)
    if type(v) == "table" and type(v.a) == "table" then return v.a.b end
end

-- Strings have methods.
---@param v any
local function stringChecked(v)
    if type(v) == "string" then return v:upper() end
end

---@param v any
local function replaced(v)
    if type(v) ~= "table" then v = {} end
    return v.a
end

---@param v any
local function replacedUnlessTable(v)
    if v == nil or not (type(v) == "table") then v = {} end
    return v.a
end

-- The condition can also be false with `v` a number.
---@param v any
---@param flag boolean
local function replacedSometimes(v, flag)
    if flag and type(v) ~= "table" then v = {} end
    return v.a
    --     ^ diag: index-any
end

---@param v any
local function typeInLocal(v)
    local kind = type(v)
    if kind == "table" then return v.a end
end

---@param v any
---@param t table
---@param s string
local function declared(v, t, s)
    ---@type table
    local held = v
    return held.a, t.a, s:upper()
end

---@class IndexAnyHolder
---@field data any
local Holder = {}

function Holder:Read()
    local data = self.data
    return data.a
    --     ^ diag: index-any ~`data` is typed `any`
end

-- Its handler's signature types these.
CreateFrame("Frame"):SetScript("OnShow", function(self) return self.GetName end)

-- ── The check, however it is written ──

---@param v any
local function comparedWithTrue(v)
    if (type(v) == "table") == true then
        print(v.a)
    end
    if true == (type(v) == "table") then print(v.a) end
    if (type(v) == "table") ~= false then print(v.a) end
    if (type(v) ~= "table") == false then print(v.a) end
    if (type(v) == "table") == false then return end
    print(v.a)
end

---@param v any
local function wronglyCompared(v)
    if (type(v) == "table") == false then print(v.a) end
    --                                          ^ diag: index-any
    if (type(v) == "table") ~= true then print(v.b) end
    --                                         ^ diag: index-any
end

---@param v any
---@param flag boolean
local function comparedChain(v, flag)
    return flag and (type(v) == "table") == true and v.a
end

---@param v any
local function comparedConjunction(v)
    if (v ~= nil and type(v) == "table") == true then return v.a end
end

---@param v any
local function negatedExit(v)
    if not (type(v) == "table") then return end
    return v.a
end

---@param v any
local function negatedExitConjunction(v)
    if not (v ~= nil and type(v) == "table") then return end
    return v.a
end

---@param v any
local function assertedTrue(v)
    assert((type(v) == "table") == true)
    return v.a
end

---@param v any
local function orChain(v)
    local missing = type(v) ~= "table" or v.a == nil
    local negated = not (type(v) == "table") or v.a == nil
    if v == nil or type(v) ~= "table" or v.a == nil then return end
end

---@param v any
local function isTable(v)
    return (type(v) == "table") == true
end

---@param v any
local function viaFunction(v)
    if isTable(v) then return v.a end
end

-- ── Loops ──

---@param list any
local function loops(list)
    if type(list) ~= "table" then return end
    for key, value in pairs(list) do
        print(key, value.name)
        --         ^ diag: index-any ~`value` is typed `any`
        if type(value) == "table" then print(value.id) end
    end
    for _, value in ipairs(list) do print(value.name) end
    --                                    ^ diag: index-any
    for _, value in next, list do print(value.name) end
    --                                  ^ diag: index-any
end

local function undeclaredLoop(list)
    for _, value in pairs(list) do print(value.name) end
    --                                   ^ diag: index-any ~`value` has no declared type
end

---@param list table<string, Frame>
local function typedLoop(list)
    for _, frame in pairs(list) do print(frame.GetName) end
end

-- ── Writes through a field ──

---@param holder IndexAnyHolder
local function writesField(holder)
    holder.data.x = 1
    --^ diag: index-any ~`holder.data` is typed `any`
    if type(holder.data) == "table" then
        holder.data.x = 1
        holder.data[1] = 2
    end
end

---@param v any
local function writesDeep(v)
    if type(v) ~= "table" then return end
    v.list[1].x = 1
    --^ diag: index-any ~`v.list` is typed `any`
end

-- Writing into an element isn't `unchecked-index`: the line before makes sure of it.
---@param members table<string, table<string, boolean>>
---@param name string
local function writesElement(members, name)
    members[name] = members[name] or {}
    members[name].online = true
end

-- An element tested or set earlier in the function was thought of.
---@type table<string, {online: boolean}>
local members = {}
---@param key string
local function testedElement(key)
    local online = members[key] and members[key].online
    if not members[key] then members[key] = { online = true } end
    return members[key].online, online
end
testedElement("a")
---@param key string
local function untestedElement(key)
    return members[key].online
    --     ^ diag: unchecked-index
end
untestedElement("a")

-- A declared local holds its type whatever is assigned to it.
---@param path string[]
---@param root any
local function declaredLocal(path, root)
    ---@type table
    local node = {}
    local untyped
    for _, key in ipairs(path) do
        node = node[key]
        untyped = root
    end
    return node.value, untyped.value
    --                 ^ diag: index-any
end
