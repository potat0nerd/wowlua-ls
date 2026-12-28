---@diagnostic disable: undefined-global, unused-local, unused-function, create-global
-- Features LuaLS has: `@operator`, `@vararg`, and the diagnostics `ambiguity-1`,
-- `cast-type-mismatch` and `unnecessary-assert`.

-- ── @operator ────────────────────────────────────────────────────────────────

---@class OpVector
---@operator add(OpVector): OpVector
---@operator mul(number): OpVector
---@operator mul(OpVector): number
---@operator unm: OpVector
---@operator len: integer
---@operator call(string): boolean
---@operator concat(string): string # a description
---@field x number

---@class OpVector3 : OpVector

---@param v OpVector
---@param w OpVector
---@param child OpVector3
local function operators(v, w, child)
    local sum = v + w
    --    ^ hover: (local) sum: OpVector {
    local scaled = v * 2
    --    ^ hover: (local) scaled: OpVector {
    local scaledLeft = 2 * v
    --    ^ hover: (local) scaledLeft: OpVector {
    local dot = v * w
    --    ^ hover: (local) dot: number
    local negated = -v
    --    ^ hover: (local) negated: OpVector {
    local length = #v
    --    ^ hover: (local) length: number
    local text = v .. "x"
    --    ^ hover: (local) text: string
    local called = v("x")
    --    ^ hover: (local) called: boolean
    local inherited = child + w
    --    ^ hover: (local) inherited: OpVector {
end

-- Operators aren't fields a constructor has to give.
---@type OpVector
local built = { x = 1 }

---@param v OpVector
local function takesVector(v) end
takesVector({ x = 1 })

-- ── @vararg ──────────────────────────────────────────────────────────────────

---@vararg number the numbers
local function sumAll(...) end
sumAll(1, "x")
--        ^ diag: type-mismatch

-- ── ambiguity-1 ──────────────────────────────────────────────────────────────

local function ambiguity(a, b)
    local n = a + b or 0
    --        ^ diag: ambiguity-1
    local m = a or 0 + b
    --        ^ diag: ambiguity-1
    local s = a .. b or ""
    --        ^ diag: ambiguity-1
    local fine = a + (b or 0)
    local alsoFine = (a + b) or 0
    local lookup = a or b + 1
    local constant = a + 1 or b
    local compared = a == b or false
    local ternary = a and b or 0 + b
    local label = a and "none" or "(" .. b .. ")"
    -- A literal that does nothing in the operation is the default meant.
    local joined = a or "" .. b
    --             ^ diag: ambiguity-1
    local percent = a or 0 .. "%"
    --              ^ diag: ambiguity-1
    local scaled = a or 1 * b
    --             ^ diag: ambiguity-1
    local chained = a or b or 0 + 20
    --              ^ diag: ambiguity-1
    -- One that does something reads as it parses.
    local spell = a or "Spell " .. b
    local period = a or 1 / 5
    local minutes = a or 5 * 60
    -- What the `or` chooses by has no default.
    local tested = a == b or 0 + b
    local negated = not a or 0 + b
end

-- ── cast-type-mismatch ───────────────────────────────────────────────────────

---@param s string
---@param u string|number
---@param v OpVector
---@param any any
local function casts(s, u, v, any)
    ---@cast s number
--           ^ diag: cast-type-mismatch
    print(s)
    ---@cast u string
    print(u)
    ---@cast v OpVector3
    print(v)
    ---@cast any number
    print(any)
    -- Correcting an inferred type is what a cast is for.
    local inferred = 1
    ---@cast inferred string
    print(inferred)
end

-- ── unnecessary-assert ───────────────────────────────────────────────────────

---@param s string
---@param o string?
local function asserts(s, o, unknown)
    assert(s, "never shown")
    --     ^ diag: unnecessary-assert
    assert(o)
    assert(unknown)
    assert(s == "a")
end

-- ── Hover on literals ────────────────────────────────────────────────────────

print(0xFF)
--    ^ hover: (number) 0xFF = 255
print(1.5e3)
--    ^ hover: (number) 1.5e3 = 1500
print("a\tb")
--     ^ hover: (string) 3 characters
print("é")
--     ^ hover: (string) 1 characters, 2 bytes

-- ── Callbacks: the arguments each caller passes ──

local ticker = { count = 0 }
function ticker:Tick() self.count = self.count + 1 end

-- `After` calls its callback with nothing, `NewTimer` with the timer.
C_Timer.After(1, ticker.Tick)
--                      ^ diag: method-without-self
C_Timer.After(1, function() ticker:Tick() end)

---@param onDone fun()
---@param onValue fun(value: table)
---@param onEither? fun()|string
local function runLater(onDone, onValue, onEither) onDone(); onValue({}); print(onEither) end
runLater(ticker.Tick, ticker.Tick, "Tick")
--              ^ diag: method-without-self
runLater(print, print, ticker.Tick)
--                            ^ diag: method-without-self

---@class SecureState
---@field step number

---@param owner Frame
---@param state SecureState
---@return number
local function onSecure(owner, state) return state.step + owner:GetWidth() end

---@type SecureState
local secureState = { step = 1 }
local secureResult = securecallfunction(onSecure, UIParent, secureState)
--    ^ hover: (local) secureResult: number
local secureOther = securecall(onSecure, UIParent, secureState)
--    ^ hover: (local) secureOther: number
securecall("ToggleBackpack", 1, "x")
print(secureResult, secureOther)

-- A frame type in another case is that frame type, as `CreateFrame` reads it.
local upperFrame = CreateFrame("BUTTON")
--    ^ hover: (local) upperFrame: Button {
print(upperFrame)
