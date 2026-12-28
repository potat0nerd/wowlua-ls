-- A library that is a plain table where `LibStub` is missing. A method passed its own
-- object, directly or through `pcall`, is called on it.
local Codec
if LibStub then
    Codec = LibStub:NewLibrary("EmbeddedCodec-1.0", 1)
    if not Codec then return end
else
    Codec = {}
end

function Codec:Read(input) return input, self end
function Codec:SafeRead(input) return pcall(self.Read, self, input) end
function Codec:Direct(input) return self.Read(self, input) end
function Codec.Static(input) return Codec.Read(Codec, input) end
--             ^ hover: (field) function EmbeddedCodec-1.0.Static(input)
