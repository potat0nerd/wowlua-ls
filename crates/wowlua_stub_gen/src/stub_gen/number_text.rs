//! Text arguments the client takes a number for.
//!
//! The widget methods that show text read it with the Lua API's string
//! conversion, so `fontString:SetText(count)` shows the number. Blizzard's
//! documentation calls the argument a `cstring`, which Ketho's stubs spell
//! `string`; this widens it to `string|number`. Other types error.
//!
//! Each method was called with a number in the retail client. A method is listed
//! only once it was: a `cstring` elsewhere may be a name or a token, where a
//! number runs but is a mistake worth reporting.

use super::*;

/// `(class, method, the parameters that take a number)`.
pub(in crate::stub_gen) const NUMBER_TEXT_PARAMS: &[(&str, &str, &[&str])] = &[
    ("FontString", "SetText", &["text"]),
    ("Button", "SetText", &["text"]),
    ("EditBox", "SetText", &["text"]),
    ("EditBox", "Insert", &["text"]),
    ("SimpleHTML", "SetText", &["text"]),
    ("GameTooltip", "SetText", &["text"]),
    ("GameTooltip", "AddLine", &["tooltipText"]),
    ("GameTooltip", "AddDoubleLine", &["textL", "textR"]),
    ("MessageFrame", "AddMessage", &["text"]),
];

/// `text` with the parameters in [`NUMBER_TEXT_PARAMS`] widened, recording each
/// `Class:Method(param)` found in `found`. `None` when nothing changed.
pub(in crate::stub_gen) fn widen_number_text_params(text: &str, found: &mut HashSet<String>) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut changed = false;
    for end in 0..lines.len() {
        let Some(name) = lines[end].strip_prefix("function ").and_then(|rest| rest.split('(').next()) else { continue };
        let Some(&(class, method, params)) = NUMBER_TEXT_PARAMS.iter()
            .find(|(class, method, _)| name.strip_prefix(class).and_then(|rest| rest.strip_prefix(':')) == Some(method))
        else {
            continue;
        };
        let start = lines[..end].iter().rposition(|line| !line.starts_with("---")).map_or(0, |at| at + 1);
        for line in &mut lines[start..end] {
            let Some(rest) = line.strip_prefix("---@param ") else { continue };
            let Some((param, ty)) = rest.split_once(' ') else { continue };
            let Some(&listed) = params.iter().find(|&&p| p == param.trim_end_matches('?')) else { continue };
            let Some(after) = ty.strip_prefix("string") else { continue };
            found.insert(format!("{class}:{method}({listed})"));
            // Widened already: a clone given to the generator as is.
            if after.starts_with('|') { continue; }
            *line = match after.strip_prefix('?') {
                Some(after) => format!("---@param {param} string|number|nil{after}"),
                None => format!("---@param {param} string|number{after}"),
            };
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

/// Widen the listed parameters in every `.lua` stub under `dir` (Ketho's
/// `Annotations/Core`). An error names any that no stub declares as a string.
pub(in crate::stub_gen) fn apply_number_text_params_to_dir(dir: &Path) -> Result<(), String> {
    let mut paths = Vec::new();
    collect_lua_paths(dir, &mut paths);
    let mut found = HashSet::default();
    for path in &paths {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        if let Some(new_text) = widen_number_text_params(&text, &mut found) {
            std::fs::write(path, new_text).map_err(|e| format!("Text parameters: writing {}: {e}", path.display()))?;
        }
    }
    let missing: Vec<String> = NUMBER_TEXT_PARAMS.iter()
        .flat_map(|(class, method, params)| params.iter().map(move |param| format!("{class}:{method}({param})")))
        .filter(|param| !found.contains(param))
        .collect();
    if !missing.is_empty() {
        return Err(format!("Text parameters: no string parameter found for {}", missing.join(", ")));
    }
    log::info!("  Text parameters taking a number: {}", found.len());
    Ok(())
}
