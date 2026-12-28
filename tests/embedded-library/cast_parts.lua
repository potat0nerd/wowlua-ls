local kit = _G["EmbeddedKit"]
function kit:CreateLabel(text) self.lastLabel = text return text end
kit.Language = kit.Language or {}
kit.Language.version = 1
function kit.Language.Register(id) return id end
kit:Declared("x")
--           ^ diag: type-mismatch
