---@diagnostic disable: unused-local, create-global
-- An embedded library no annotation declares: `NewLibrary` creates its class.
local MAJOR, MINOR = "EmbeddedGlow-1.0", 3
local lib, oldMinor = LibStub:NewLibrary(MAJOR, MINOR)
if not lib then return end

function lib.Start(frame, count) return count + 1 end
function lib:Stop(frame) return "stopped" end
