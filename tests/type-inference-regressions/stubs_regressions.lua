-- Regression tests for FrameXML enum stubs (4.1) and signature overrides (4.2).

-- 4.1: Multi-line CamelCase FrameXML constant/enum tables are generated.
local _sortDefault = AuraContainerSortMethod.Default
--    ^ hover: (local) _sortDefault: number
--                                           ^ hover: (field) Default: number = 0
local _sortReverse = AuraContainerSortDirection.Reverse
--    ^ hover: (local) _sortReverse: number
--                                              ^ hover: (field) Reverse: number = 1
local _badSort = AuraContainerSortMethod.NoSuchSortMode
--                                       ^ diag: undefined-field

-- 4.2: GetSpecialization returns nilable `number?`.
local specIdx = C_SpecializationInfo.GetSpecialization()
--    ^ hover: (local) specIdx: number?
if specIdx ~= nil then
    local _n = specIdx + 1
    --    ^ hover: (local) _n: number
end

-- 4.2: string.byte returns nilable `number?`.
local b1 = string.byte("abc", 1)
--    ^ hover: (local) b1: number?
if b1 ~= nil then
    local _b = b1 + 1
    --    ^ hover: (local) _b: number
end

-- 4.2: string.find returns correlated `(integer, integer, ...string) | (nil)` so
-- guarding on `s` narrows `e` (and captures) to non-nil.
local s, e, cap = string.find("hello 123", "(%d+)")
--    ^ hover: (local) s: number?
if s ~= nil then
    local _end = e
    --    ^ hover: (local) _end: number
    local _cap = cap
    --    ^ hover: (local) _cap: string
    local _sub = string.sub("hello 123", s, e)
    --    ^ hover: (local) _sub: string
end
