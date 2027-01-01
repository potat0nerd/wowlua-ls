//! What is wrong with a UI XML file: what the client can't read, what it ignores, and
//! names nothing defines.
//!
//! A rule that fires on working code is worse than one that is missing, so anything
//! that can't be decided from here (a name with `$parent`, a method of a frame whose
//! template isn't known) isn't reported.

use super::parse::{entity, DocumentKind, Span, TokenKind, XmlDocument};
use super::schema::{schemas_for, AttributeRule, Schema, ValueKind};
use super::target::{children_named, declaration, element_tag_at, handler_frame, lua_type, references, sources, LuaQuery, Reference, Workspace};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use lsp_types::DiagnosticSeverity;

use crate::annotations::{diagnostic_directive_arguments, parse_diagnostic_directive, DiagnosticSuppression, SuppressionKind};
use crate::collections::{HashMap, HashSet};
use crate::diagnostics::{self, DiagnosticDef};
use crate::lsp::diagnostics::is_suppressed;
use crate::syntax::stack::ensure_sufficient_stack;
use crate::syntax::tree::ParseErrorKind;
use crate::xml_scan::{is_script_element, is_valid_global_name as is_identifier, xml_element_to_frame_type};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlDiagnostic {
    pub code: &'static str,
    pub severity: DiagnosticSeverity,
    pub span: Span,
    pub message: String,
}

fn finding(def: &DiagnosticDef, span: Span, message: String) -> XmlDiagnostic {
    XmlDiagnostic { code: def.code, severity: def.severity, span, message }
}

/// The problems of `doc`, less those its project's settings or its own comments turn
/// off. None for XML that isn't a WoW addon's, and for libraries and ignored files.
pub fn run_diagnostics(doc: &XmlDocument, workspace: &Workspace) -> Vec<XmlDiagnostic> {
    let Some(kind) = doc.kind() else { return Vec::new() };
    let (configs, path) = (workspace.configs, workspace.path);
    if configs.is_ignored(path) || configs.is_library(path) {
        return Vec::new();
    }
    let mut found: Vec<XmlDiagnostic> = doc.errors.iter()
        .map(|e| finding(&diagnostics::XML_SYNTAX, e.span, e.message.clone()))
        .collect();
    check_scripts(doc, &mut found);
    if kind == DocumentKind::Ui {
        check_schema(doc, workspace, &mut found);
        check_references(doc, workspace, &mut found);
        check_methods(doc, workspace, &mut found);
    }
    let disabled = configs.disabled_diagnostics_for(path);
    let severities = configs.severity_overrides_for(path);
    let suppressions = suppressions(doc);
    let line_starts: Vec<usize> = doc.text.match_indices('\n').map(|(i, _)| i).collect();
    found.retain(|d| {
        let line = |offset: usize| line_starts.partition_point(|&end| end < offset) as u32;
        // A comment above a tag, or after it, is for all of its lines.
        let of_tag = |offset: usize, kind: SuppressionKind| {
            suppressions.iter().filter(|s| s.kind == kind).any(|s| is_suppressed(d.code, line(offset), std::slice::from_ref(s)))
        };
        let tag = element_tag_at(doc, d.span.start).map(|e| doc.elements[e].open);
        !disabled.contains(d.code)
            && !is_suppressed(d.code, line(d.span.start), &suppressions)
            && !tag.is_some_and(|tag| of_tag(tag.start, SuppressionKind::DisableNextLine) || of_tag(tag.end - 1, SuppressionKind::DisableLine))
    });
    for d in &mut found {
        if let Some(&severity) = severities.get(d.code) {
            d.severity = severity;
        }
    }
    found.sort_by_key(|d| (d.span.start, d.span.end));
    found
}

/// What the document's `<!-- @diagnostic disable-next-line: code -->` comments turn off.
fn suppressions(doc: &XmlDocument) -> Vec<DiagnosticSuppression> {
    doc.tokens.iter()
        .filter(|t| t.kind == TokenKind::Comment)
        .filter_map(|t| {
            let text = doc.slice(t.span).trim_start_matches("<!--").trim_end_matches("-->");
            let rest = text.trim_start().trim_start_matches('-').trim_start().strip_prefix("@diagnostic")?;
            // A comment over several lines counts where it ends, before what it is for.
            let line = doc.text[..t.span.end].matches('\n').count() as u32;
            parse_diagnostic_directive(diagnostic_directive_arguments(rest).trim(), line)
        })
        .collect()
}

/// Inline Lua that doesn't parse: script handlers, `<Script>` bodies and key bindings.
fn check_scripts(doc: &XmlDocument, found: &mut Vec<XmlDiagnostic>) {
    for (index, element) in doc.elements.iter().enumerate() {
        let name = doc.name(index);
        if !(is_script_element(name) || name.eq_ignore_ascii_case("Script")) || element.close.is_none() {
            continue;
        }
        let Some((lua, start)) = script_text(doc, index) else { continue };
        let tree = crate::syntax::parser::parse(&lua);
        // The first alone: in a few lines of Lua the others follow from it.
        if let Some(error) = tree.errors.iter().filter(|e| e.kind == ParseErrorKind::Syntax).min_by_key(|e| e.start) {
            let at = |offset: u32| (start + offset as usize).min(doc.text.len());
            found.push(finding(&diagnostics::XML_SYNTAX, Span::new(at(error.start), at(error.end)), format!("Lua: {}", error.message)));
        }
    }
}

/// The Lua inside `element`, and where it starts in the document. Entities are replaced
/// by what they stand for, and everything that isn't Lua by spaces, so positions in it
/// stay positions in the document.
fn script_text(doc: &XmlDocument, element: usize) -> Option<(String, usize)> {
    let content = doc.content(element);
    let start = content.first()?.start;
    let mut lua = String::new();
    for span in content {
        lua.extend(std::iter::repeat_n(' ', span.start.saturating_sub(start + lua.len())));
        let mut text = doc.slice(span);
        while let Some(at) = text.find('&') {
            lua.push_str(&text[..at]);
            text = &text[at..];
            let (character, length) = entity(text).unwrap_or(('&', 1));
            // No character is longer than what writes it.
            lua.push(character);
            lua.extend(std::iter::repeat_n(' ', length.saturating_sub(character.len_utf8())));
            text = &text[length..];
        }
        lua.push_str(text);
    }
    (!lua.trim().is_empty()).then_some((lua, start))
}

/// The problems every client the addon is for has with its elements and attributes: a
/// file for two of them may hold what only one reads.
fn check_schema(doc: &XmlDocument, workspace: &Workspace, found: &mut Vec<XmlDiagnostic>) {
    let mut schemas = schemas_for(workspace.configs.addon_flavors_for(workspace.path)).into_iter();
    let Some(first) = schemas.next() else { return };
    let mut problems = schema_problems(doc, first);
    // A frame declared `intrinsic="true"` is an element of its own.
    problems.retain(|d| d.code != diagnostics::XML_UNKNOWN_ELEMENT.code || !workspace.has_class(doc.slice(d.span)));
    for schema in schemas {
        let others: HashSet<Span> = schema_problems(doc, schema).into_iter().map(|d| d.span).collect();
        problems.retain(|d| others.contains(&d.span));
    }
    found.extend(problems);
}

/// The type `schema` gives each element, where it has one there.
pub fn element_types<'a>(doc: &XmlDocument, schema: &'a Schema) -> Vec<Option<&'a str>> {
    let mut types: Vec<Option<&str>> = Vec::with_capacity(doc.elements.len());
    for (index, element) in doc.elements.iter().enumerate() {
        let name = doc.name(index);
        types.push(match element.parent {
            None => schema.root(name),
            Some(parent) => types[parent].and_then(|kind| schema.element_type(kind)?.child(name)).map(|(_, kind)| kind),
        });
    }
    types
}

fn schema_problems(doc: &XmlDocument, schema: &Schema) -> Vec<XmlDiagnostic> {
    let types = element_types(doc, schema);
    let mut problems = Vec::new();
    for (index, element) in doc.elements.iter().enumerate() {
        let name = doc.name(index);
        let Some(kind) = types[index].and_then(|kind| schema.element_type(kind)) else {
            // Inside an element that has no place itself, nothing has one.
            if let Some(parent) = element.parent.filter(|&parent| types[parent].is_some()) {
                problems.push(misplaced(doc, schema, name, element.name, doc.name(parent)));
            }
            continue;
        };
        for attribute in &element.attributes {
            let written = doc.slice(attribute.name);
            // Namespaces (`xmlns`, `xsi:schemaLocation`) are for XML tools.
            if written.contains(':') || written.eq_ignore_ascii_case("xmlns") {
                continue;
            }
            let Some((known, rule)) = kind.attribute(written) else {
                let hint = suggestion(written, kind.attributes().map(|(name, _)| name));
                problems.push(finding(&diagnostics::XML_UNKNOWN_ATTRIBUTE, attribute.name,
                    format!("`<{name}>` has no `{written}` attribute, so the game ignores it.{hint}")));
                continue;
            };
            if let Some(value) = attribute.value
                && let Some(message) = invalid_value(known, doc.slice(value), rule, schema)
            {
                // An empty value has no text to underline.
                let span = if value.start == value.end { attribute.span } else { value };
                problems.push(finding(&diagnostics::XML_INVALID_VALUE, span, message));
            } else if let Some(value) = attribute.value
                && doc.slice(value).trim() == "1"
                && matches!(known, "hidden" | "virtual")
                && kind.attribute("frameStrata").is_some()
            {
                // The client takes `1` for every other boolean, a texture's `hidden` too.
                problems.push(finding(&diagnostics::XML_INVALID_VALUE, value,
                    format!("A frame's `{known}` has to be `true`: the game reads `1` as `false` here.")));
            }
        }
        // A template of the file itself, which nothing could name.
        if element.complete
            && element.parent.is_some_and(|parent| doc.elements[parent].parent.is_none())
            && doc.value(index, "virtual").is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
            && doc.attribute(index, "name").is_none()
        {
            problems.push(finding(&diagnostics::XML_MISSING_ATTRIBUTE, element.name, "A template needs a `name`.".to_string()));
        }
        // A tag still being typed isn't missing anything yet.
        for (required, _) in kind.attributes().filter(|(_, rule)| rule.required && element.complete) {
            if doc.attribute(index, required).is_none() {
                problems.push(finding(&diagnostics::XML_MISSING_ATTRIBUTE, element.name, format!("`<{name}>` needs a `{required}` attribute.")));
            }
        }
    }
    problems
}

fn misplaced(doc: &XmlDocument, schema: &Schema, name: &str, span: Span, parent: &str) -> XmlDiagnostic {
    if !schema.has_element(name) {
        let hint = suggestion(name, doc.elements.iter().enumerate()
            .find(|(_, e)| e.name == span)
            .and_then(|(_, e)| element_types(doc, schema)[e.parent?])
            .and_then(|kind| schema.element_type(kind))
            .into_iter().flat_map(|kind| kind.children()));
        return finding(&diagnostics::XML_UNKNOWN_ELEMENT, span, format!("There is no `<{name}>` element.{hint}"));
    }
    let places = schema.parents_of(name);
    let goes = match places.as_slice() {
        [] => String::new(),
        places if places.len() <= 3 => format!(" It goes in {}.", places.iter().map(|p| format!("`<{p}>`")).collect::<Vec<_>>().join(" or ")),
        _ => String::new(),
    };
    finding(&diagnostics::XML_MISPLACED_ELEMENT, span, format!("`<{name}>` can't be directly in `<{parent}>`.{goes}"))
}

/// Why `value` isn't one the attribute `name` takes.
fn invalid_value(name: &str, value: &str, rule: &AttributeRule, schema: &Schema) -> Option<String> {
    let trimmed = value.trim();
    let number = |what: &str| {
        let Ok(number) = trimmed.parse::<f64>() else {
            return Some(format!("`{name}` takes {what}, not `{value}`."));
        };
        match (rule.min, rule.max) {
            (Some(min), Some(max)) if !(min..=max).contains(&number) => Some(format!("`{name}` goes from {min} to {max}.")),
            (Some(min), None) if number < min => Some(format!("`{name}` can't be less than {min}.")),
            (None, Some(max)) if number > max => Some(format!("`{name}` can't be more than {max}.")),
            _ => None,
        }
    };
    match &rule.kind {
        ValueKind::Text => None,
        ValueKind::Boolean => (!["true", "false", "1", "0"].iter().any(|v| trimmed.eq_ignore_ascii_case(v)))
            .then(|| format!("`{name}` is `true` or `false`, not `{value}`.")),
        ValueKind::Number => number("a number"),
        ValueKind::Integer => match trimmed.parse::<f64>() {
            Ok(n) if n.fract() != 0.0 => Some(format!("`{name}` takes a whole number, not `{value}`.")),
            _ => number("a whole number"),
        },
        ValueKind::Enum(_) => {
            let values = schema.values(&rule.kind)?;
            if values.iter().any(|v| v.eq_ignore_ascii_case(trimmed)) {
                return None;
            }
            let list = values.iter().map(|v| format!("`{v}`")).collect::<Vec<_>>().join(", ");
            Some(format!("`{value}` isn't a value of `{name}`. Values: {list}."))
        }
    }
}

/// " Did you mean `x`?", for the name closest to `written` if it's a likely slip.
fn suggestion<'a>(written: &str, names: impl Iterator<Item = &'a str>) -> String {
    let written = written.to_ascii_lowercase();
    let allowed = if written.len() <= 4 { 1 } else { 2 };
    names.map(|name| (edits(&written, &name.to_ascii_lowercase()), name))
        .filter(|&(edits, _)| edits <= allowed)
        .min()
        .map_or(String::new(), |(_, name)| format!(" Did you mean `{name}`?"))
}

/// How many characters to insert, delete, replace or swap to get from `a` to `b`.
fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let replaced = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = replaced.min(rows[i - 1][j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            row.push(best);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

/// The file that `written`, in the XML file at `xml`, names, if it exists.
pub fn referenced_file(xml: &Path, written: &str) -> Option<PathBuf> {
    let from = |addon: &Path| crate::config::xml_file_path(xml, addon, written).filter(|path| path.is_file());
    from(xml.parent()?).or_else(|| addon_folders(xml).find_map(from))
}

/// The folders above `path` that have a `.toc`: its addon's, and for a library with a
/// `.toc` of its own, that one's first.
pub fn addon_folders(path: &Path) -> impl Iterator<Item = &Path> {
    path.ancestors().skip(1).filter(|dir| {
        std::fs::read_dir(dir).is_ok_and(|mut files| {
            files.any(|file| file.is_ok_and(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("toc"))))
        })
    })
}

/// Templates, mixins, handler functions and files that don't exist.
fn check_references(doc: &XmlDocument, workspace: &Workspace, found: &mut Vec<XmlDiagnostic>) {
    // What this document declares counts before it is saved, from there on: the client
    // reads a file from the top.
    let mut declared: HashMap<String, usize> = HashMap::default();
    for element in 0..doc.elements.len() {
        if let Some(name) = doc.value(element, "name") {
            declared.entry(name.to_ascii_lowercase()).or_insert(element);
        }
    }
    for (element, parsed) in doc.elements.iter().enumerate() {
        for index in 0..parsed.attributes.len() {
            for (kind, span) in references(doc, element, index) {
                let name = doc.slice(span);
                let handler = kind == Reference::Global && is_script_element(doc.name(element));
                if kind == Reference::File {
                    if referenced_file(workspace.path, name).is_none() {
                        found.push(finding(&diagnostics::XML_NONEXISTENT_FILE, span, format!("File `{name}` does not exist.")));
                    }
                    continue;
                }
                if !is_identifier(name) {
                    continue;
                }
                let declared = if kind == Reference::Template { declared.get(&name.to_ascii_lowercase()) } else { None };
                if declared.is_some_and(|&at| at > element) && is_created_at_once(doc, element) && !workspace.declares_elsewhere(name) {
                    found.push(finding(&diagnostics::XML_UNDEFINED_TEMPLATE, span,
                        format!("`{name}` is declared further down: the game needs a template above its first use.")));
                    continue;
                }
                if workspace.has_global(name) {
                    continue;
                }
                match kind {
                    Reference::Template if declared.is_none() && workspace.template(name).is_none() => {
                        found.push(finding(&diagnostics::XML_UNDEFINED_TEMPLATE, span, format!("No template named `{name}`.")));
                    }
                    Reference::Mixin if !workspace.has_mixin(name) => {
                        found.push(finding(&diagnostics::XML_UNDEFINED_MIXIN, span, format!("Mixin `{name}` isn't defined in any Lua file.")));
                    }
                    Reference::Global if handler => {
                        found.push(finding(&diagnostics::XML_UNDEFINED_HANDLER, span, format!("Function `{name}` isn't defined in any Lua file.")));
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Whether the client creates `element` as it reads it, and needs what it inherits then.
/// What is in a template is looked up when something is created from that, but a virtual
/// font is an object like any.
fn is_created_at_once(doc: &XmlDocument, element: usize) -> bool {
    let is_font = |e: usize| ["Font", "FontFamily"].iter().any(|font| doc.name(e).eq_ignore_ascii_case(font));
    let is_template = |e: usize| ["virtual", "intrinsic"].iter().any(|a| doc.value(e, a).is_some_and(|v| v.trim().eq_ignore_ascii_case("true")));
    is_font(element) || !std::iter::once(element).chain(doc.ancestors(element)).any(is_template)
}

/// `method=` handlers the frame has no method for.
fn check_methods(doc: &XmlDocument, workspace: &Workspace, found: &mut Vec<XmlDiagnostic>) {
    let mut lua = String::new();
    let mut known = Known::new(workspace);
    // Each handler's method, with where the Lua below names it.
    let mut methods: Vec<(Span, usize)> = Vec::new();
    for (element, parsed) in doc.elements.iter().enumerate() {
        for index in 0..parsed.attributes.len() {
            for (kind, span) in references(doc, element, index) {
                if kind != Reference::Method || !is_identifier(doc.slice(span)) {
                    continue;
                }
                let Some(frame) = handler_frame(doc, element).filter(|&frame| known.frame(doc, frame)) else { continue };
                let Some(of) = lua_type(doc, frame, workspace) else { continue };
                let query = LuaQuery::member(&of, doc.slice(span));
                lua.push_str("do\n");
                methods.push((span, lua.len() + query.offset));
                lua.push_str(&query.text);
                lua.push_str("end\n");
            }
        }
    }
    if methods.is_empty() {
        return;
    }
    let tree = crate::syntax::parser::parse(&lua);
    let analysis = crate::lsp::analyze_path_parsed(workspace.path, workspace.pre_globals, workspace.configs, &tree);
    let undefined: HashSet<usize> = analysis.run_diagnostics(&tree).into_iter()
        .filter(|d| d.code == diagnostics::UNDEFINED_FIELD.code)
        .map(|d| d.start)
        .collect();
    for (span, offset) in methods {
        if undefined.contains(&offset) {
            found.push(finding(&diagnostics::XML_UNDEFINED_HANDLER, span, format!("This frame has no method `{}`.", doc.slice(span))));
        }
    }
}

/// What is known of the frames and templates whose methods are checked. A template's
/// own file says what it is made of: the index leaves out names it can't resolve.
struct Known<'a> {
    workspace: &'a Workspace<'a>,
    /// The files templates are declared in, parsed.
    files: HashMap<PathBuf, Option<Rc<XmlDocument>>>,
    /// Whether all members of a template are known, once found out. One that is being
    /// looked into counts as known: a template can't change that by inheriting itself.
    templates: HashMap<String, bool>,
}

impl<'a> Known<'a> {
    fn new(workspace: &'a Workspace<'a>) -> Self {
        Known { workspace, files: HashMap::default(), templates: HashMap::default() }
    }

    /// Whether every method `frame` has is known. A frame inside another gets more from
    /// that one's template, by its `parentKey`, but not before its scripts are set.
    fn frame(&mut self, doc: &XmlDocument, frame: usize) -> bool {
        let is_known = |kind: Reference, name: &str, known: &mut Self| match kind {
            Reference::Mixin => known.workspace.knows_methods(name),
            _ => known.template(name),
        };
        let widget = doc.name(frame);
        !adds_members(doc, frame)
            && (xml_element_to_frame_type(widget).is_some() || self.template(widget))
            && sources(doc, frame).all(|(kind, name)| is_known(kind, name, self))
    }

    fn template(&mut self, name: &str) -> bool {
        let Some(name) = self.workspace.template(name) else { return false };
        if let Some(&known) = self.templates.get(&name) {
            return known;
        }
        self.templates.insert(name.clone(), true);
        // One that isn't declared in the addon's XML is a stub's, or a Lua class.
        let path = self.workspace.pre_globals.class_locations.get(&name).map(|location| location.path.clone())
            .filter(|path| path.is_absolute() || path.exists())
            .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")));
        let known = path.is_none_or(|path| {
            let file = self.files.entry(path.clone()).or_insert_with(|| {
                Some(Rc::new(super::parse_xml(&crate::syntax::read_source_file(&path).ok()?)))
            });
            let Some(file) = file.clone() else { return false };
            declaration(&file, &name).is_some_and(|element| ensure_sufficient_stack(|| self.frame(&file, element)))
        });
        self.templates.insert(name, known);
        known
    }
}

/// Whether `frame` may have members its mixins and templates don't say: a `KeyValue` set
/// to a global, or what its `<OnLoad>` adds (`Mixin(self, X)`, `self.Refresh = …`).
fn adds_members(doc: &XmlDocument, frame: usize) -> bool {
    let of_global = |e: usize| doc.value(e, "type").is_some_and(|kind| kind.trim().eq_ignore_ascii_case("global"));
    let uses_self = |e: usize| {
        doc.attribute(e, "function").is_some() || doc.content(e).into_iter().any(|span| {
            let text = doc.slice(span);
            // Calling its own method adds nothing.
            text.match_indices("self").any(|(i, word)| {
                let is_name = |c: char| c.is_alphanumeric() || c == '_';
                let after = &text[i + word.len()..];
                !text[..i].ends_with(is_name) && !after.starts_with(is_name) && !after.trim_start().starts_with(':')
            })
        })
    };
    children_named(doc, frame, "KeyValues").flat_map(|values| children_named(doc, values, "KeyValue")).any(of_global)
        || children_named(doc, frame, "Scripts").flat_map(|scripts| children_named(doc, scripts, "OnLoad")).any(uses_self)
}
