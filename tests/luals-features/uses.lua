---@diagnostic disable: undefined-global
PkgWidget:Refresh()
--        ^ diag: access-package
print(PkgWidget.cache)
--              ^ diag: access-package
print(PkgWidget.title)

---@diagnostic disable-next-line: invisible
PkgWidget:Refresh()

-- Not even from the class's own methods in another file.
function PkgWidget:Show()
    self:Refresh()
    --   ^ diag: access-package
end

-- Operators of a class another file declares.
---@param v PkgVector
local function operators(v)
    local dot = v * v
    --    ^ hover: (local) dot: number
    local scaled = v * 2
    --    ^ hover: (local) scaled: PkgVector {
    local called = v("x")
    --    ^ hover: (local) called: boolean
    print(dot, scaled, called)
end
operators(PkgVector)

PkgWidget.
--        ^ comp: Show, package, title
