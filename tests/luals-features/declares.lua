---@diagnostic disable: create-global
---@class PkgWidget
---@field package cache number[]
---@field title string
---@field package string
PkgWidget = {}

---@package
function PkgWidget:Refresh() end

-- The file declaring a package member may use it anywhere.
PkgWidget:Refresh()
local count = PkgWidget.cache
--    ^ hover: (local) count: number[]
print(count)

-- A field may be called `package`, too.
local named = PkgWidget.package
--    ^ hover: (local) named: string
print(named)

---@class PkgChild : PkgWidget
PkgChild = {}
PkgChild:Refresh()

---@class PkgVector
---@operator add(PkgVector): PkgVector
---@operator mul(number): PkgVector
---@operator mul(PkgVector): number
---@operator call(string): boolean
---@field x number
PkgVector = {}
