---@diagnostic disable: unused-local
-- need-check-nil on calls resolved against an @overload

---@class NcnItem
---@class NcnHost
local NcnHost = {}

-- Overloads that tie as the best fit: the call is checked against the first,
-- so the possibly-nil argument keeps its need-check-nil.
---@param item NcnItem
---@param b boolean
---@overload fun(self: NcnHost, item: NcnItem, b: number|string): number
---@overload fun(self: NcnHost, item: NcnItem, b: string|number|table): string
function NcnHost:Tie(item, b) end

---@type NcnItem?
local ncnMaybeItem
---@type number|string
local ncnNumOrStr
NcnHost:Tie(ncnMaybeItem, ncnNumOrStr)
--          ^ diag: need-check-nil

-- An optional overload param takes a possibly-nil argument.
---@param item string
---@param all? boolean
---@overload fun(self: NcnHost, item: string, other?: string, all?: boolean)
function NcnHost:Opt(item, all) end

---@type string?
local ncnMaybeName
NcnHost:Opt("x", ncnMaybeName, true)

local ncnFrame = CreateFrame("Frame")
---@type number?
local ncnMaybeOffset
ncnFrame:SetPoint("TOPLEFT", 0, ncnMaybeOffset)

-- Assigned unless it is there: each operand of a false `or` is false.
---@param widths number[]
local function assignedUnlessThere(widths)
    ---@type {width: number}?
    local row
    for _, width in ipairs(widths) do
        if not row or (width > 0 and row.width + width > 100) then
            row = { width = 0 }
        end
        row.width = row.width + width
    end
end
assignedUnlessThere({})

-- Past the loop, which may not run, the `nil` from before it stands; a `repeat`
-- body always runs.
---@param widths number[]
local function setPastLoops(widths)
    ---@type {width: number}?
    local last
    for _ = 1, 2 do
        for _, width in ipairs(widths) do
            if not last or width > last.width then
                last = { width = width }
            end
            print(last.width)
        end
        print(last.width)
        --    ^ diag: need-check-nil
    end
    print(last.width)
    --    ^ diag: need-check-nil
    ---@type {width: number}?
    local once
    repeat
        if not once or #widths > once.width then
            once = { width = 1 }
        end
    until once.width > 0
    print(once.width)
end
setPastLoops({})
