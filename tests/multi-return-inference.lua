---@diagnostic disable: unused-local, unused-function
-- Body-derived return-arity inference for functions with NO `@return`
-- annotation. The inferred arity must reflect the values actually returned
-- (the widest arity across all return statements), NOT collapse to the first
-- or single value. A collapsed arity would (a) hover as a single return and
-- (b) false-positive `unbalanced-assignments` when the multi-return result is
-- destructured to the matching number of variables.
--
-- The exhaustive diagnostic harness is the core guard here: every
-- exact-arity destructure below must produce NO diagnostic. `diag:` lines
-- assert the genuine over-destructure / single-value true positives.

-- ── Basic: three literal returns, one statement ─────────────────────────────
local function triple() return 1, 2, 3 end
local tr1, tr2, tr3 = triple()
local _ = tr1
--        ^ hover: (local) tr1: number
local _ = tr3
--        ^ hover: (local) tr3: number

-- ── Mixed value types are tracked per slot ──────────────────────────────────
local function mixed() return 1, "x", true end
local mx1, mx2, mx3 = mixed()
local _ = mx1
--        ^ hover: (local) mx1: number
local _ = mx2
--        ^ hover: (local) mx2: string

-- ── Multiple branches, same arity (no nil → no correlated synthesis) ─────────
---@param x boolean
local function branches(x)
  if x then return 10, 20 end
  return 30, 40
end
local br1, br2 = branches(true)
local _ = br1
--        ^ hover: (local) br1: number

-- ── Branches with DIFFERENT value counts → widest arity wins (here 3) ────────
-- The widest branch is in the middle; arity must still be 3, not 1 or 2.
---@param n number
local function widest(n)
  if n == 1 then return 1 end
  if n == 2 then return 1, 2, 3 end
  return 1, 2
end
local wd1, wd2, wd3 = widest(2)
local _ = wd3
--        ^ hover: (local) wd3: number?

-- ── Early bare `return` (no values) + a multi-value return ───────────────────
-- The bare return makes every slot optional but must not shrink the arity.
---@param x boolean
local function early(x)
  if not x then return end
  return 1, 2, 3
end
local ea1, ea2, ea3 = early(true)
local _ = ea1
--        ^ hover: (local) ea1: number?

-- ── Correlated set-or-nil (synthesized return-only overloads) ────────────────
---@param x boolean
local function corr(x)
  if x then return 1, 2, 3 end
  return nil, nil, nil
end
local co1, co2, co3 = corr(true)
local _ = co2
--        ^ hover: (local) co2: number?

-- ── A function that really returns ONE value keeps arity 1 ───────────────────
local function single() return 42 end
local sg = single()
local _ = sg
--        ^ hover: (local) sg: number
local sg1, sg2 = single()
-- ^ diag: unbalanced-assignments

-- ── Over-destructuring a multi-return past its arity still warns ─────────────
local ov1, ov2, ov3, ov4 = triple()
-- ^ diag: unbalanced-assignments

-- ── Vararg pass-through return: arity is unbounded → never warn ──────────────
local function vararg(...) return ... end
local vg1, vg2, vg3 = vararg(1, 2)

-- ── Tail-call pass-through: callee may yield more values → never warn ────────
local function tailWrap() return triple() end
local tw1, tw2, tw3, tw4 = tailWrap()

-- ── Dynamic trailing return → arity is a LOWER bound, not an exact count ──────
-- A value pulled from a dynamically-built `table<K,V>` (or any other source the
-- inference can only type as `any`) makes the literal return count a *lower*
-- bound on what the function effectively yields. A caller may legitimately
-- destructure more variables than there are syntactic return slots (filling a
-- fixed set of locals from a variable-length parse), so the exhaustive harness
-- must see NO `unbalanced-assignments` on these over-destructures.

-- Typed leading slots, dynamic (`any`) trailing slot pulled from a table<K,V>.
local function dynTail()
  ---@type table<number, any>
  local t = {}
  return 1, 2, t[3] or 0
end
local dt1, dt2, dt3, dt4, dt5 = dynTail()  -- 5 vars from 3 slots, trailing `any` → no warning
local _ = dt3
--        ^ hover: (local) dt3: any

-- Mirrors the real addon repro: a nested local with a bare early `return` plus a
-- multi-value return whose trailing values are dynamic table positions. The
-- author over-destructures by one (a pre-declared var left nil) — not a warning.
---@param ok boolean
local function parseLike(ok)
  if not ok then return end
  ---@type table<number, any>
  local s = {}
  return 1, s[15], s[17], s[19] or 0
end
local pl1, pl2, pl3, pl4, pl5 = parseLike(true)  -- 5 vars from 4 slots, trailing `any` → no warning
local _ = pl1
--        ^ hover: (local) pl1: number?

-- ── Precision guard: only the TRAILING slot's dynamism matters ───────────────
-- Leading `any` values do NOT relax the check — a confidently-typed trailing
-- slot keeps an exact arity, so over-destructuring past it still warns.
local function dynLeadTypedTail()
  ---@type table<number, any>
  local t = {}
  return t[1], t[2], 3
end
local lt1, lt2, lt3, lt4 = dynLeadTypedTail()
-- ^ diag: unbalanced-assignments

-- Any `return` passing on a call's values leaves the count open, not only the one
-- with the most slots.
---@param deep boolean
local function tailInOneBranch(deep)
  if deep then return triple() end
  return 1, 2
end
local tb1, tb2, tb3 = tailInOneBranch(true)

-- ── A function defined per branch ────────────────────────────────────────────
-- A call may reach any of them: it gives as many values as the one returning the
-- most, each of the types they give there.
local cond = single() > 1
local pick
if cond then
  function pick() return 1, 2 end
else
  function pick() return 1, "b", true end
end
local pb1, pb2, pb3 = pick()
--         ^ hover: (local) pb2: number | string
local _ = pb3
--        ^ hover: (local) pb3: true?
local pb4, pb5, pb6, pb7 = pick()
-- ^ diag: unbalanced-assignments

local assigned
if cond then
  assigned = function() return 1 end
else
  assigned = function() return triple() end
end
local as1, as2, as3, as4 = assigned()

local chosen = cond and single or triple
local ch1, ch2, ch3 = chosen()
--              ^ hover: (local) ch3: number?
local ch4, ch5, ch6, ch7 = chosen()
-- ^ diag: unbalanced-assignments

-- A field's definitions, likewise.
local Lib = {}
if cond then
  function Lib:Get() return 1 end
  Lib.Info = function(x) return x, 1 end
else
  function Lib:Get() return "s", 2 end
  Lib.Info = function(x) return x, 1, "z" end
end
local ge1, ge2 = Lib:Get()
local in1, in2, in3 = Lib.Info(5)
local ge3, ge4, ge5 = Lib:Get()
-- ^ diag: unbalanced-assignments
local in4, in5, in6, in7 = Lib.Info(5)
-- ^ diag: unbalanced-assignments

-- Nested array tables whose elements hold functions of differing return arity
-- keep every section's rows distinct through generic list iteration.
---@generic V
---@param list V[]
---@return fun(t: V[], i?: number): number, V
local function each(list) return nil --[[@as any]] end

local sections = {
  { key = "a", rows = { { fn = single } } },
  { key = "b", rows = { { fn = triple } } },
}
local byKey = {}
for _, sec in each(sections) do
  byKey[sec.key] = sec
end
for _, sec in each(sections) do
  local found = byKey[sec.key]
  if found then
    for _, row in each(found.rows) do
      local r1, r2, r3 = row.fn()
      --             ^ hover: (local) r3: number?
      local r4, r5, r6, r7 = row.fn()
      -- ^ diag: unbalanced-assignments
    end
  end
end
