---@class RefSharedNs
---@field title string
local ns = select(2, ...)

ns:Refresh()
print(ns.limit, ns.title)
