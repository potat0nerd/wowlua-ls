local a = { 1, 2, 3 }
local b = { 1, 2, 3, 4 }
--          ^ hint: [1]
--             ^ hint: [2]
--                ^ hint: [3]
--                   ^ hint: [4]
local c = { x = 1, 2 }
--                 ^ hint: [1]
print(a) print(b, c)
--      ^ hint: ;
print(a); print(b)
do print(a) end
