-- Test: non-boolean-condition diagnostic (conditions relying on truthiness)
---@diagnostic disable: unused-local, unused-function, undefined-global, empty-block, shadowed-local

---@class NbcItem
---@field name string?
---@field shown boolean
---@field locked boolean?

---@alias NbcFlag boolean

---@return boolean
local function isReady() return true end

---@return string?
local function findName() return nil end

---@generic T
---@param item NbcItem?
---@param count number
---@param flag boolean
---@param maybe boolean?
---@param anything any
---@param alias NbcFlag
---@param generic T
---@param seen table<string, boolean>
local function conditions(item, count, flag, maybe, anything, alias, generic, seen)
  -- ── Booleans pass ──────────────────────────────────────────────────────────
  if flag then end
  if not flag then end
  if alias then end
  if isReady() then end
  if seen["a"] then end
  if item ~= nil then end
  if count > 0 and flag then end
  if not (item == nil or flag) then end
  if maybe == true then end
  if anything ~= nil then end
  if type(anything) == "string" then end
  while true do break end
  repeat until isReady()

  -- A comparison is a boolean even when its operands' types are unknown
  if unknownGlobal == anotherUnknown then end

  -- ── Anything else is flagged ───────────────────────────────────────────────
  if item then end
  -- ^ diag: non-boolean-condition
  if not item then end
  -- ^ diag: non-boolean-condition
  if count then end
  -- ^ diag: non-boolean-condition
  if maybe then end
  -- ^ diag: non-boolean-condition
  if anything then end
  -- ^ diag: non-boolean-condition
  if generic then end
  -- ^ diag: non-boolean-condition
  if unknownGlobal then end
  -- ^ diag: non-boolean-condition
  if findName() then end
  -- ^ diag: non-boolean-condition

  -- Every kind of condition
  if flag then
  elseif findName() then
  -- ^ diag: non-boolean-condition
  end
  while findName() do end
  -- ^ diag: non-boolean-condition
  repeat until findName()
  -- ^ diag: non-boolean-condition

  -- ── Operands of `and`/`or`/`not` ───────────────────────────────────────────
  if item and flag then end
  -- ^ diag: non-boolean-condition
  if flag or (item) then end
  -- ^ diag: non-boolean-condition
  if flag and not (flag or item) then end
  -- ^ diag: non-boolean-condition

  -- ── Narrowing still applies ────────────────────────────────────────────────
  if item ~= nil and item.shown then end
  if maybe ~= nil and maybe then end
  if item ~= nil then
    if item.locked then end
    -- ^ diag: non-boolean-condition
  end

  -- ── Outside a condition, truthiness is fine ────────────────────────────────
  local name = findName() or "unnamed"
  local text = item and item.name
  local negated = not item

  ---@diagnostic disable-next-line: non-boolean-condition
  if item then end
end

---@param value any
---@return boolean
local function IsTruthy(value)
    return canaccessvalue(value) and not not value
--                                           ^ diag: non-boolean-condition ~use `value ~= nil`
end

---@param flag boolean
---@param value any
local function explicitChecks(flag, value)
    local valid = not not flag
    local grouped = not (not value)
--                           ^ diag: non-boolean-condition
    return canaccessvalue(value) and value ~= nil
end

---@param value any
---@param flag boolean
local function booleanConversions(value, flag)
    local direct = value and true or false
--                 ^ diag: non-boolean-condition
    local grouped = ((value) and (true)) or (false)
--                    ^ diag: non-boolean-condition
    local dual = (value or false) and true
--                ^ diag: non-boolean-condition
    if value and true or false then end
--     ^ diag: non-boolean-condition
    local valid = flag and true or false
    local compared = value == true or value == false or value ~= nil
end

-- This fixture runs without WoW API stubs.
---@type fun(value: any): boolean
local canaccessvalue

---@param value any
---@return boolean
local function guardedConversion(value)
    return canaccessvalue(value) and value and true or false
--                                   ^ diag: non-boolean-condition ~use `value ~= nil`
end

---@param value any
local function presentAndNotFalse(value)
    return value ~= nil and value ~= false
end

---@param input string|false|nil
local function guardedString(input)
    if presentAndNotFalse(input) then
        local text = input
        --    ^ hover: (local) text: string
    end
end
