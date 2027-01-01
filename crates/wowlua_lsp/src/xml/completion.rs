//! Completions in UI XML: elements, attributes, and the values and names they take.

use super::diagnostics::element_types;
use super::docs;
use super::parse::{Span, TokenKind, XmlDocument};
use super::schema::{schemas_for, AttributeRule, ElementType, Schema, ValueKind};
use super::target::{element_tag_at, handler_frame, keyed_children, lua_type, references, resolve_key, KeyTarget, LuaQuery, Reference, Workspace};
use crate::collections::HashSet;
use crate::types::{SymbolIdentifier, TableIndex, ValueType};
use crate::xml_scan::{is_script_element, is_valid_global_name as is_identifier, xml_element_to_frame_type};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Element,
    Attribute,
    Value,
    Template,
    Mixin,
    Function,
    File,
    Key,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub kind: ItemKind,
    /// What to put at `replace`, as a snippet if `snippet`.
    pub insert: String,
    pub snippet: bool,
    pub replace: Span,
    /// Those of a lower one come first.
    pub rank: u8,
}

impl Item {
    fn new(label: impl Into<String>, kind: ItemKind, replace: Span) -> Item {
        let label = label.into();
        Item { insert: label.clone(), label, detail: None, documentation: None, kind, snippet: false, replace, rank: 0 }
    }

    fn detail(self, detail: impl Into<String>) -> Item {
        Item { detail: Some(detail.into()), ..self }
    }
}

/// What can be typed at `offset`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completions {
    pub items: Vec<Item>,
    /// Whether there are more than the ones given, for a longer prefix to find.
    pub incomplete: bool,
}

/// What completing asks of the Lua engine: the methods of an object.
pub type MethodsOf<'a> = &'a dyn Fn(LuaQuery) -> Vec<String>;

/// The completions at `offset`. `snippets`: whether the editor fills in placeholders.
pub fn completions(doc: &XmlDocument, offset: usize, workspace: &Workspace, snippets: bool, methods_of: MethodsOf) -> Completions {
    // XML that isn't a WoW addon's, unless nothing says yet which it is.
    if doc.kind().is_none() && !doc.elements.is_empty() {
        return Completions::default();
    }
    let completer = Completer {
        doc, offset, workspace, snippets, methods_of,
        schemas: schemas_for(workspace.configs.addon_flavors_for(workspace.path)),
    };
    let mut found = completer.run();
    found.items.sort_by(|a, b| (a.rank, &a.label).cmp(&(b.rank, &b.label)));
    let mut seen: HashSet<String> = HashSet::default();
    found.items.retain(|item| seen.insert(item.label.clone()));
    if found.items.len() > crate::MAX_COMPLETIONS {
        found.items.truncate(crate::MAX_COMPLETIONS);
        found.incomplete = true;
    }
    found
}

struct Completer<'a> {
    doc: &'a XmlDocument,
    offset: usize,
    workspace: &'a Workspace<'a>,
    snippets: bool,
    methods_of: MethodsOf<'a>,
    schemas: Vec<&'static Schema>,
}

impl Completer<'_> {
    fn run(&self) -> Completions {
        let all = |items| Completions { items, incomplete: false };
        if let Some(element) = self.tag() {
            let parsed = &self.doc.elements[element];
            if self.offset <= parsed.name.end {
                return all(self.elements(parsed.parent, parsed.name));
            }
            let index = parsed.attributes.iter().position(|a| a.span.touches(self.offset));
            let Some(index) = index else {
                if let Some((index, value)) = self.open_value(element) {
                    return self.values(element, index, value);
                }
                let typed_space = self.doc.text[..self.offset].ends_with(char::is_whitespace);
                return all(if typed_space { self.attributes(element, Span::new(self.offset, self.offset)) } else { Vec::new() });
            };
            let attribute = &parsed.attributes[index];
            if attribute.name.touches(self.offset) {
                return all(self.attributes(element, attribute.name));
            }
            return match attribute.value {
                Some(value) if value.touches(self.offset) => self.values(element, index, value),
                _ => Completions::default(),
            };
        }
        let before = &self.doc.text[..self.offset];
        let Some(open) = before.rfind('<') else { return Completions::default() };
        let inside_other = self.doc.tokens.iter().any(|t| {
            matches!(t.kind, TokenKind::Comment | TokenKind::CData | TokenKind::Declaration) && t.span.start <= open && open < t.span.end && self.offset < t.span.end
        });
        if inside_other {
            return Completions::default();
        }
        match &before[open + 1..] {
            "" => all(self.elements(self.doc.enclosing(open), Span::new(self.offset, self.offset))),
            typed if typed.starts_with('/') && !typed.contains(|c: char| c == '>' || c.is_whitespace()) => {
                let Some(element) = self.doc.enclosing(open).or_else(|| self.closed_at(open)) else { return Completions::default() };
                // The rest of a name the cursor is in goes too.
                let after = &self.doc.text[self.offset..];
                let rest = after.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | ':' | '-' | '.'))).unwrap_or(after.len());
                let end = if after[rest..].trim_start_matches([' ', '\t']).starts_with('>') { "" } else { ">" };
                let name = self.doc.name(element);
                let item = Item::new(name, ItemKind::Element, Span::new(open + 2, self.offset + rest));
                all(vec![Item { insert: format!("{name}{end}"), ..item }])
            }
            _ => Completions::default(),
        }
    }

    /// The element the closing tag at `open` closes.
    fn closed_at(&self, open: usize) -> Option<usize> {
        self.doc.elements.iter().position(|e| e.close.is_some_and(|close| close.start == open))
    }

    /// The element whose opening tag the cursor is in.
    fn tag(&self) -> Option<usize> {
        let element = element_tag_at(self.doc, self.offset).or_else(|| {
            // After a tag still being typed, which ends with its last word.
            let element = self.doc.elements.partition_point(|e| e.open.start < self.offset).checked_sub(1)?;
            let after = self.doc.text.get(self.doc.elements[element].open.end..self.offset)?;
            (!self.doc.elements[element].complete && after.trim().is_empty()).then_some(element)
        })?;
        let parsed = &self.doc.elements[element];
        (!parsed.complete || self.offset < parsed.open.end).then_some(element)
    }

    /// The value being typed, if the cursor is after spaces in one that has no closing
    /// quote yet: the parser ends it at its last word.
    fn open_value(&self, element: usize) -> Option<(usize, Span)> {
        let attributes = &self.doc.elements[element].attributes;
        let index = attributes.iter().rposition(|a| a.span.end < self.offset)?;
        let value = attributes[index].value.filter(|value| value.end == attributes[index].span.end)?;
        let gap = self.doc.slice(Span::new(value.end, self.offset));
        (gap.trim().is_empty() && !gap.contains('\n')).then_some((index, Span::new(value.start, self.offset)))
    }

    /// What the schemas say of `element`.
    fn types(&self, element: usize) -> Vec<(&'static Schema, &'static ElementType)> {
        self.schemas.iter()
            .filter_map(|&schema| {
                // One that can't be where it is gets what it would take elsewhere.
                let kind = element_types(self.doc, schema)[element].or_else(|| schema.root(self.doc.name(element)))?;
                Some((schema, schema.element_type(kind)?))
            })
            .collect()
    }

    fn elements(&self, parent: Option<usize>, replace: Span) -> Vec<Item> {
        let Some(parent) = parent else {
            return ["Ui", "Bindings"].into_iter().map(|name| self.element(name, None, replace)).collect();
        };
        if self.doc.name(parent).eq_ignore_ascii_case("Bindings") {
            return vec![self.element("Binding", None, replace)];
        }
        self.types(parent).into_iter()
            .flat_map(|(schema, kind)| kind.children().map(move |name| (name, kind.child(name).and_then(|(_, kind)| schema.element_type(kind)))))
            .map(|(name, kind)| self.element(name, kind, replace))
            .collect()
    }

    fn element(&self, name: &str, kind: Option<&ElementType>, replace: Span) -> Item {
        let mut item = Item::new(name, ItemKind::Element, replace);
        item.documentation = docs::element(name).map(str::to_string);
        item.detail = xml_element_to_frame_type(name).map(str::to_string);
        // The rest of the tag is there already when only its name is being changed.
        let rest = self.doc.text[replace.end..].split(['\r', '\n']).next().unwrap_or_default();
        if !self.snippets || !(rest.trim().is_empty() || rest.trim_start().starts_with('<')) {
            return item;
        }
        let (has_children, has_attributes) = kind.map_or((true, false), |kind| (kind.children().next().is_some(), kind.attributes().next().is_some()));
        item.insert = match (has_children, has_attributes) {
            (true, false) => format!("{name}>\n\t$0\n</{name}>"),
            (false, true) if !is_script_element(name) => format!("{name} $0/>"),
            _ => return item,
        };
        item.snippet = true;
        item
    }

    fn attributes(&self, element: usize, replace: Span) -> Vec<Item> {
        let parsed = &self.doc.elements[element];
        let tag = self.doc.name(element);
        // One that isn't the attribute being typed.
        let given = |name: &str| parsed.attributes.iter().any(|a| a.name != replace && self.doc.slice(a.name).eq_ignore_ascii_case(name));
        let has_value = self.doc.text[replace.end..].trim_start().starts_with('=');
        self.types(element).into_iter()
            .flat_map(|(schema, kind)| kind.attributes().map(move |(name, rule)| (schema, name, rule)))
            .filter(|(_, name, _)| !given(name))
            .map(|(schema, name, rule)| {
                let mut item = Item::new(name, ItemKind::Attribute, replace).detail(describe(rule));
                item.documentation = docs::attribute(tag, name).map(str::to_string);
                if self.snippets && !has_value {
                    let choices: Vec<String> = values_of(rule, schema).into_iter().map(|v| v.replace(['|', ','], "")).collect();
                    let value = if choices.is_empty() { "$1".to_string() } else { format!("${{1|{}|}}", choices.join(",")) };
                    item.insert = format!("{name}=\"{value}\"");
                    item.snippet = true;
                }
                item
            })
            .collect()
    }

    fn values(&self, element: usize, index: usize, value: Span) -> Completions {
        // The name of a list being typed, or an empty one between two separators.
        let separator = |c: char| c == ',' || c.is_whitespace();
        let text = self.doc.slice(value);
        let cursor = self.offset - value.start;
        let start = text[..cursor].rfind(separator).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
        let end = text[cursor..].find(separator).map_or(text.len(), |i| cursor + i);
        let item = Span::new(value.start + start, value.start + end);
        let typed = &text[start..cursor];
        let all = |items| Completions { items, incomplete: false };
        match self.reference_kind(element, index) {
            Some(Reference::Template) => self.templates(element, typed, item),
            Some(Reference::Mixin) => self.globals(typed, item, ItemKind::Mixin, |name, kind, in_lua| {
                matches!(kind, ValueType::Table(_)) && (in_lua || name.ends_with("Mixin"))
            }),
            Some(Reference::Global) if is_script_element(self.doc.name(element)) => {
                self.globals(typed, item, ItemKind::Function, |_, kind, in_lua| in_lua && matches!(kind, ValueType::Function(_)))
            }
            Some(Reference::Method) => {
                let of = handler_frame(self.doc, element).and_then(|frame| lua_type(self.doc, frame, self.workspace));
                let methods = of.map_or(Vec::new(), |of| (self.methods_of)(LuaQuery::member(&of, "")));
                all(methods.into_iter().map(|name| Item::new(name, ItemKind::Function, value)).collect())
            }
            Some(Reference::File) => self.files(value),
            Some(Reference::Key) => all(self.keys(element, value)),
            Some(Reference::Global) => all((0..self.doc.elements.len())
                .filter_map(|e| self.doc.value(e, "name"))
                .chain(["UIParent", "$parent"])
                .map(|name| Item::new(name, ItemKind::Value, value))
                .collect()),
            None => {
                let name = self.doc.slice(self.doc.elements[element].attributes[index].name);
                all(self.types(element).into_iter()
                    .filter_map(|(schema, kind)| Some((schema, kind.attribute(name)?.1)))
                    .flat_map(|(schema, rule)| values_of(rule, schema))
                    .map(|name| Item::new(name, ItemKind::Value, value))
                    .collect())
            }
        }
    }

    /// What the attribute names, when its value may be empty still.
    fn reference_kind(&self, element: usize, index: usize) -> Option<Reference> {
        if let Some((kind, _)) = references(self.doc, element, index).first() {
            return Some(*kind);
        }
        let attribute = &self.doc.elements[element].attributes[index];
        let value = attribute.value?;
        // As if a name were typed there.
        let text = format!("<{0} {1}=\"x\"{2}/>", self.doc.name(element), self.doc.slice(attribute.name),
            if self.doc.value(element, "type").is_some_and(|t| t.eq_ignore_ascii_case("global")) { " type=\"global\"" } else { "" });
        let sample = super::parse_xml(&text);
        (self.doc.slice(value).trim_matches([',', ' ']).is_empty()).then(|| references(&sample, 0, 0).first().map(|(kind, _)| *kind)).flatten()
    }

    fn templates(&self, element: usize, typed: &str, replace: Span) -> Completions {
        let tag = self.doc.name(element);
        let pre_globals = self.workspace.pre_globals;
        let own = |found: &mut Vec<Item>| found.extend((0..self.doc.elements.len())
            .filter(|&e| e != element && self.doc.value(e, "virtual").is_some_and(|v| v.eq_ignore_ascii_case("true")))
            .filter_map(|e| Some((self.doc.value(e, "name").filter(|name| is_identifier(name))?, e)))
            .map(|(name, e)| Item::new(name, ItemKind::Template, replace).detail(self.doc.name(e))));
        let widget = xml_element_to_frame_type(tag);
        if tag.eq_ignore_ascii_case("Font") || tag.eq_ignore_ascii_case("FontFamily") || widget == Some("FontString") {
            let is_font = |kind: &ValueType| match kind {
                ValueType::Table(Some(table)) => self.is_or_inherits(*table, &["Font"]),
                _ => false,
            };
            return self.globals(typed, replace, ItemKind::Template, |_, kind, _| is_font(kind));
        }
        // A frame can start from any kind of frame, a texture from a texture.
        let Some(widget) = widget.and_then(|widget| pre_globals.classes.get(widget)) else { return Completions::default() };
        let family: Vec<&str> = ["Frame", "TextureBase", "Texture", "Line", "AnimationGroup", "Animation"].into_iter()
            .filter(|name| self.is_or_inherits(*widget, &[name])).take(1).collect();
        let mut items = Vec::new();
        own(&mut items);
        items.retain(|item| starts_with(&item.label, typed));
        items.extend(pre_globals.classes.iter()
            .filter(|(name, _)| starts_with(name, typed) && is_identifier(name))
            .filter(|(name, _)| pre_globals.class_locations.get(*name).is_some_and(|location| {
                let path = location.path.to_string_lossy();
                path.ends_with(".xml") || path.ends_with(".xml.annotated.lua") || path.ends_with("FrameXMLTemplates.lua") || name.ends_with("Template")
            }))
            .filter(|(_, table)| self.is_or_inherits(**table, &family))
            // A named frame has a class too, and nothing can start from it.
            .filter(|(name, _)| !pre_globals.scope0_symbols.contains_key(&SymbolIdentifier::Name((*name).clone())))
            .map(|(name, _)| {
                // The addon's own, then what Blizzard means for use, then the rest: many
                // are the parts of one window.
                let own = pre_globals.class_locations.get(name).is_some_and(|location| location.path.is_absolute());
                let rank = if own { 0 } else if name.ends_with("Template") { 1 } else { 2 };
                Item { rank, ..Item::new(name, ItemKind::Template, replace) }
            }));
        Completions { items, incomplete: false }
    }

    fn is_or_inherits(&self, table: TableIndex, names: &[&str]) -> bool {
        let named = |table: TableIndex| self.workspace.pre_globals.table(table).class_name.as_deref().is_some_and(|name| names.contains(&name));
        named(table) || self.workspace.pre_globals.table(table).parent_classes.iter().any(|&parent| named(parent))
    }

    /// Globals starting with `typed` that `wanted` takes: by name, type, and whether the
    /// workspace's own Lua defines them.
    fn globals(&self, typed: &str, replace: Span, kind: ItemKind, wanted: impl Fn(&str, &ValueType, bool) -> bool) -> Completions {
        let pre_globals = self.workspace.pre_globals;
        let items = pre_globals.scope0_symbols.iter().chain(&pre_globals.framexml_scope0_symbols)
            .filter_map(|(id, &symbol)| match id {
                SymbolIdentifier::Name(name) if starts_with(name, typed) => Some((name, symbol)),
                _ => None,
            })
            .filter(|(name, symbol)| {
                let of_workspace = pre_globals.symbol_locations.get(symbol)
                    .is_some_and(|location| location.path.is_absolute() && !location.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")));
                pre_globals.sym(*symbol).versions.last().and_then(|version| version.resolved_type.as_ref())
                    .is_some_and(|kind| wanted(name, kind, of_workspace))
            })
            .map(|(name, _)| Item { rank: u8::from(kind == ItemKind::Mixin && !name.ends_with("Mixin")), ..Item::new(name, kind, replace) })
            .collect();
        Completions { items, incomplete: false }
    }

    fn files(&self, value: Span) -> Completions {
        let Some(folder) = self.workspace.path.parent() else { return Completions::default() };
        let separator = if self.doc.text.contains("file=\"") && self.doc.text.matches('/').count() == 0 { '\\' } else { self.separator() };
        let found = crate::toc::queries::complete_file_paths(&self.doc.text, value.start as u32, self.offset as u32, folder, separator);
        let own = self.workspace.path.file_name().map(|name| name.to_string_lossy().into_owned());
        let items = found.into_iter()
            .filter(|item| own.as_deref() != Some(item.label.as_str()))
            .map(|item| Item { detail: item.detail, ..Item::new(item.label, ItemKind::File, value) })
            .collect();
        Completions { items, incomplete: false }
    }

    /// The separator the document's paths have, `\` if none has one.
    fn separator(&self) -> char {
        let paths = || (0..self.doc.elements.len()).filter_map(|e| self.doc.value(e, "file"));
        let of = |c: char| paths().filter(|path| path.contains(c)).count();
        if of('/') > of('\\') { '/' } else { '\\' }
    }

    /// The next key of a path such as `$parent.Icon`, the whole path being replaced.
    fn keys(&self, element: usize, value: Span) -> Vec<Item> {
        let typed = &self.doc.text[value.start..self.offset];
        let Some((path, _)) = typed.rsplit_once('.') else {
            return vec![Item::new("$parent", ItemKind::Key, value)];
        };
        let Some(KeyTarget::Element(at)) = resolve_key(self.doc, element, path) else { return Vec::new() };
        keyed_children(self.doc, at)
            .map(|(key, child)| Item::new(format!("{path}.{key}"), ItemKind::Key, value).detail(self.doc.name(child)))
            .chain([Item::new(format!("{path}.$parent"), ItemKind::Key, value)])
            .collect()
    }
}

fn starts_with(name: &str, typed: &str) -> bool {
    name.get(..typed.len()).is_some_and(|start| start.eq_ignore_ascii_case(typed))
}

/// The values to offer for an attribute.
fn values_of(rule: &AttributeRule, schema: &Schema) -> Vec<String> {
    match &rule.kind {
        ValueKind::Boolean => vec!["true".to_string(), "false".to_string()],
        kind => schema.values(kind).map(<[String]>::to_vec).unwrap_or_default(),
    }
}

/// What an attribute takes, in a few words.
pub fn describe(rule: &AttributeRule) -> String {
    let kind = match &rule.kind {
        ValueKind::Text => "text",
        ValueKind::Boolean => "true or false",
        ValueKind::Integer => "whole number",
        ValueKind::Number => "number",
        ValueKind::Enum(_) => "one of a list",
    };
    let range = match (rule.min, rule.max) {
        (Some(min), Some(max)) => format!(", {min} to {max}"),
        (Some(min), None) => format!(", at least {min}"),
        (None, Some(max)) => format!(", at most {max}"),
        (None, None) => String::new(),
    };
    let default = rule.default.as_ref().map_or(String::new(), |default| format!(", `{default}` if not given"));
    format!("{kind}{range}{default}{}", if rule.required { ", required" } else { "" })
}
