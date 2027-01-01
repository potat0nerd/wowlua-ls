//! What the names in UI XML refer to: templates, mixins, script handlers, files, frames.
//!
//! Lua names are looked up by asking the Lua engine, with a line of Lua that says the
//! same ([`LuaQuery`]): it knows every global, class and inherited member already.

use std::path::Path;
use std::sync::Arc;

use super::parse::{Span, Token, TokenKind, XmlDocument};
use super::schema::schemas_for;
use crate::config::ProjectConfigs;
use crate::pre_globals::PreResolvedGlobals;
use crate::types::{Expr, SymbolIdentifier, TableIndex, ValueType};
use crate::xml_scan::{is_script_element, is_valid_global_name as is_identifier, xml_element_to_frame_type};

/// What an addon XML file is read against.
#[derive(Clone, Copy)]
pub struct Workspace<'a> {
    pub pre_globals: &'a Arc<PreResolvedGlobals>,
    pub configs: &'a ProjectConfigs,
    /// The XML file.
    pub path: &'a Path,
}

impl Workspace<'_> {
    pub fn has_class(&self, name: &str) -> bool {
        self.pre_globals.classes.contains_key(name)
    }

    /// The template `name` as it is declared: a virtual frame, whose class has its name,
    /// or a font, a global. The client finds both in any case.
    pub fn template(&self, name: &str) -> Option<String> {
        if self.has_class(name) || self.has_global(name) {
            return Some(name.to_string());
        }
        let global = |(id, _): (&SymbolIdentifier, _)| match id {
            SymbolIdentifier::Name(known) if known.eq_ignore_ascii_case(name) => Some(known.clone()),
            _ => None,
        };
        self.pre_globals.classes.keys().find(|known| known.eq_ignore_ascii_case(name)).cloned()
            .or_else(|| self.pre_globals.scope0_symbols.iter().find_map(global))
            .or_else(|| self.pre_globals.framexml_scope0_symbols.iter().find_map(global))
    }

    /// Whether another file, or Lua code, declares the template `name`.
    pub fn declares_elsewhere(&self, name: &str) -> bool {
        let Some(name) = self.template(name) else { return false };
        let id = SymbolIdentifier::Name(name.clone());
        let class = self.pre_globals.class_locations.get(&name);
        let global = [&self.pre_globals.scope0_symbols, &self.pre_globals.framexml_scope0_symbols].into_iter()
            .find_map(|symbols| self.pre_globals.symbol_locations.get(symbols.get(&id)?));
        // One declared twice has a location for each.
        class.into_iter().chain(global).chain(self.pre_globals.class_locations_for_name(&name)).any(|location| location.path != self.path)
            || (class.is_none() && global.is_none())
    }

    /// The class of the mixin `name`: its global table's, which may have another name,
    /// else the one XML files naming it give it.
    pub fn mixin_class(&self, name: &str) -> Option<String> {
        self.global_table(name).and_then(|table| self.pre_globals.table(table).class_name.clone())
            .or_else(|| self.has_class(name).then(|| name.to_string()))
    }

    fn global_table(&self, name: &str) -> Option<TableIndex> {
        let id = SymbolIdentifier::Name(name.to_string());
        let symbol = self.pre_globals.scope0_symbols.get(&id).or_else(|| self.pre_globals.framexml_scope0_symbols.get(&id))?;
        match self.pre_globals.sym(*symbol).versions.last()?.resolved_type.as_ref()? {
            ValueType::Table(table) => *table,
            _ => None,
        }
    }

    /// Whether the methods of the mixin `name` are known. None are of one a function
    /// fills in when it runs, which doesn't mean it has none.
    pub fn knows_methods(&self, name: &str) -> bool {
        let of_class = self.mixin_class(name).and_then(|class| self.pre_globals.classes.get(&class).copied());
        [self.global_table(name), of_class].into_iter().flatten().any(|table| {
            self.pre_globals.table(table).fields.values().any(|field| matches!(self.pre_globals.expr(field.expr), Expr::FunctionDef(_)))
        })
    }

    /// Whether the mixin `name` is defined: by more than the XML naming it, which gives
    /// it a class already.
    pub fn has_mixin(&self, name: &str) -> bool {
        let from_xml = |path: &Path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml"));
        self.has_global(name)
            || self.has_class(name) && self.pre_globals.class_locations.get(name).is_some_and(|location| !from_xml(&location.path))
    }

    /// Whether Lua code, a stub or the project's settings define the global `name`.
    pub fn has_global(&self, name: &str) -> bool {
        let id = SymbolIdentifier::Name(name.to_string());
        self.pre_globals.scope0_symbols.contains_key(&id)
            || self.pre_globals.framexml_scope0_symbols.contains_key(&id)
            || self.configs.declares_global(self.path, name)
    }
}

/// What an attribute's value names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    /// A virtual frame or a font to inherit from.
    Template,
    /// A global table whose members the frame gets.
    Mixin,
    /// A global: a script handler's function, a frame to anchor to, a font.
    Global,
    /// A method of the frame, as its script handler.
    Method,
    /// A file, relative to the XML file's folder.
    File,
    /// A path of `parentKey`s from the frame (`$parent.Icon`).
    Key,
}

/// The names in `element`'s attribute `index`, with where each is. Values that name
/// nothing give none.
pub fn references(doc: &XmlDocument, element: usize, index: usize) -> Vec<(Reference, Span)> {
    let attribute = &doc.elements[element].attributes[index];
    let Some(value) = attribute.value else { return Vec::new() };
    let tag = doc.name(element);
    let one = |kind: Reference| {
        let text = doc.slice(value);
        let start = value.start + (text.len() - text.trim_start().len());
        let end = start + text.trim().len();
        if start < end { vec![(kind, Span::new(start, end))] } else { Vec::new() }
    };
    let list = |kind: Reference| items(doc, value).into_iter().map(|span| (kind, span)).collect();
    match doc.slice(attribute.name).to_ascii_lowercase().as_str() {
        "inherits" => list(Reference::Template),
        "mixin" | "securemixin" => list(Reference::Mixin),
        "function" if is_script_element(tag) => one(Reference::Global),
        "method" if is_script_element(tag) => one(Reference::Method),
        "file" if tag.eq_ignore_ascii_case("Script") || tag.eq_ignore_ascii_case("Include") => one(Reference::File),
        "relativeto" | "parent" | "style" => one(Reference::Global),
        "relativekey" | "targetkey" => one(Reference::Key),
        "value" if doc.value(element, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("global")) => one(Reference::Global),
        _ => Vec::new(),
    }
}

/// The names of a comma-separated list, as the scan splits it.
fn items(doc: &XmlDocument, value: Span) -> Vec<Span> {
    let text = doc.slice(value);
    let separator = |c: char| c == ',' || c.is_whitespace();
    let mut items = Vec::new();
    let mut start = 0;
    for part in text.split(separator) {
        if !part.is_empty() {
            items.push(Span::new(value.start + start, value.start + start + part.len()));
        }
        // Every separator is one byte but for exotic whitespace.
        start += part.len() + text[start + part.len()..].chars().next().map_or(0, char::len_utf8);
    }
    items
}

/// The attribute of an element `offset` is in, with both their indices.
pub fn attribute_at(doc: &XmlDocument, offset: usize) -> Option<(usize, usize)> {
    let element = element_tag_at(doc, offset)?;
    let attribute = doc.elements[element].attributes.iter().position(|a| a.span.touches(offset))?;
    Some((element, attribute))
}

/// The element whose opening tag `offset` is in.
pub fn element_tag_at(doc: &XmlDocument, offset: usize) -> Option<usize> {
    let next = doc.elements.partition_point(|e| e.open.start < offset);
    let element = next.checked_sub(1)?;
    (offset <= doc.elements[element].open.end).then_some(element)
}

/// What the cursor is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The name in an element's opening or closing tag.
    Element { element: usize, span: Span },
    Attribute { element: usize, index: usize },
    /// The value of an attribute, where it is a plain value.
    Value { element: usize, index: usize },
    Reference { element: usize, kind: Reference, span: Span },
}

pub fn target_at(doc: &XmlDocument, offset: usize) -> Option<Target> {
    let closing = doc.tokens.iter().find(|t| matches!(t.kind, TokenKind::Close(Some(_))) && t.span.touches(offset) && t.span.start < offset);
    if let Some(&Token { kind: TokenKind::Close(Some(element)), span }) = closing {
        return Some(Target::Element { element, span: Span::new(span.start + 2, span.start + 2 + doc.name(element).len()) });
    }
    if let Some((element, index)) = attribute_at(doc, offset) {
        let attribute = &doc.elements[element].attributes[index];
        if attribute.name.touches(offset) {
            return Some(Target::Attribute { element, index });
        }
        let reference = references(doc, element, index).into_iter().find(|(_, span)| span.touches(offset));
        return Some(match reference {
            Some((kind, span)) => Target::Reference { element, kind, span },
            None => Target::Value { element, index },
        });
    }
    let element = element_tag_at(doc, offset)?;
    let span = doc.elements[element].name;
    span.touches(offset).then_some(Target::Element { element, span })
}

/// What a path of `parentKey`s leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyTarget {
    /// An element of this document.
    Element(usize),
    /// A member of the element a template gives, by this name.
    Member(usize, String),
}

/// The object the `path` (`$parent.Icon`) of an attribute of `element` leads to.
pub fn resolve_key(doc: &XmlDocument, element: usize, path: &str) -> Option<KeyTarget> {
    // A path starts from the object the element is about: an `<Anchor>`'s is the one
    // being placed.
    let mut at = if is_object(doc, element) { element } else { doc.ancestors(element).find(|&e| is_object(doc, e))? };
    let mut segments = path.split('.').map(str::trim).peekable();
    while let Some(segment) = segments.next() {
        if segment.eq_ignore_ascii_case("$parent") {
            at = doc.ancestors(at).find(|&e| is_object(doc, e))?;
        } else if let Some(child) = keyed_children(doc, at).find(|&(key, _)| key == segment) {
            at = child.1;
        } else {
            // Past this document, only the next name can be looked up.
            return segments.peek().is_none().then(|| KeyTarget::Member(at, segment.to_string()));
        }
    }
    Some(KeyTarget::Element(at))
}

/// Whether the element is an object (a frame, a texture), not a part of one's
/// description. One the schema doesn't have is taken for an addon's own
/// (`intrinsic="true"`).
fn is_object(doc: &XmlDocument, element: usize) -> bool {
    let name = doc.name(element);
    xml_element_to_frame_type(name).is_some() || !schemas_for(0).iter().any(|schema| schema.has_element(name))
}

/// The objects in `element` that have a `parentKey`, with it.
pub fn keyed_children(doc: &XmlDocument, element: usize) -> impl Iterator<Item = (&str, usize)> {
    (element + 1..doc.elements.len())
        .take_while(move |&e| doc.ancestors(e).any(|a| a == element))
        .filter(move |&e| is_object(doc, e) && doc.ancestors(e).find(|&a| is_object(doc, a)) == Some(element))
        .filter_map(|e| Some((doc.value(e, "parentKey")?, e)))
}

/// The element that declares `name`, in any case.
pub fn declaration(doc: &XmlDocument, name: &str) -> Option<usize> {
    (0..doc.elements.len()).find(|&e| doc.value(e, "name").is_some_and(|declared| declared.eq_ignore_ascii_case(name)))
}

/// The Lua type of the object `element` creates: what it mixes in, the last mixin
/// first as it is applied over the others, what it inherits, and its widget type.
/// Names nothing defines are left out.
pub fn lua_type(doc: &XmlDocument, element: usize, workspace: &Workspace) -> Option<String> {
    // An addon's own element is of the class it is declared by.
    let widget = xml_element_to_frame_type(doc.name(element)).map(str::to_string)
        .or_else(|| workspace.template(doc.name(element)).filter(|name| workspace.has_class(name)))?;
    let mut types: Vec<String> = Vec::new();
    for (kind, name) in sources(doc, element).filter(|(_, name)| is_identifier(name)) {
        match kind {
            Reference::Mixin => {
                if let Some(class) = workspace.mixin_class(name) {
                    types.insert(0, class);
                }
            }
            _ => types.extend(workspace.template(name).filter(|name| workspace.has_class(name))),
        }
    }
    // A named frame has what Lua code defines on it by that name.
    if let Some(name) = doc.value(element, "name").filter(|name| is_identifier(name) && workspace.has_class(name)) {
        types.insert(0, name.to_string());
    }
    types.push(widget);
    Some(types.join(" & "))
}

/// The templates and mixins `element` names, in its attributes and in the `<Mixins>` in
/// it.
pub fn sources(doc: &XmlDocument, element: usize) -> impl Iterator<Item = (Reference, &str)> {
    let attributes = (0..doc.elements[element].attributes.len())
        .flat_map(move |index| references(doc, element, index))
        .filter(|(kind, _)| matches!(kind, Reference::Template | Reference::Mixin))
        .map(|(kind, span)| (kind, doc.slice(span)));
    let elements = children_named(doc, element, "Mixins")
        .flat_map(|mixins| children_named(doc, mixins, "Mixin"))
        .filter_map(|mixin| Some((Reference::Mixin, doc.value(mixin, "key")?.trim())));
    attributes.chain(elements)
}

/// The elements directly in `element` with this name.
pub fn children_named<'a>(doc: &'a XmlDocument, element: usize, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    doc.elements[element].children.iter().copied().filter(move |&child| doc.name(child).eq_ignore_ascii_case(name))
}

/// A piece of Lua that means what a name in the XML does, and where in it the name is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LuaQuery {
    pub text: String,
    pub offset: usize,
}

impl LuaQuery {
    fn new(before: &str, name: &str, after: &str) -> LuaQuery {
        LuaQuery { text: format!("{before}{name}{after}\n"), offset: before.len() }
    }

    /// Reading the global `name`.
    pub fn global(name: &str) -> LuaQuery {
        LuaQuery::new("local _ = ", name, "")
    }

    /// Naming the class `name`.
    pub fn class(name: &str) -> LuaQuery {
        LuaQuery::new("---@type ", name, "\nlocal _")
    }

    /// Reading the member `name` of an object of type `of`.
    pub fn member(of: &str, name: &str) -> LuaQuery {
        LuaQuery::new(&format!("---@type {of}\nlocal object\nlocal _ = object."), name, "")
    }
}

/// The Lua that resolves `name`, a `kind` of reference on `element`. `None` for one Lua
/// has no name for.
pub fn lua_query(doc: &XmlDocument, element: usize, kind: Reference, name: &str, workspace: &Workspace) -> Option<LuaQuery> {
    match kind {
        Reference::Template | Reference::Mixin | Reference::Global => {
            if !name.split('.').all(is_identifier) {
                return None;
            }
            if kind != Reference::Template {
                return Some(LuaQuery::global(name));
            }
            let declared = workspace.template(name)?;
            Some(if workspace.has_class(&declared) { LuaQuery::class(&declared) } else { LuaQuery::global(&declared) })
        }
        Reference::Method if is_identifier(name) => {
            let frame = handler_frame(doc, element)?;
            Some(LuaQuery::member(&lua_type(doc, frame, workspace)?, name))
        }
        Reference::Method | Reference::File | Reference::Key => None,
    }
}

/// The element a script handler's is for: `<Frame><Scripts><OnLoad>`.
pub fn handler_frame(doc: &XmlDocument, handler: usize) -> Option<usize> {
    let scripts = doc.elements[handler].parent.filter(|&e| doc.name(e).eq_ignore_ascii_case("Scripts"))?;
    doc.elements[scripts].parent
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse_xml;

    /// The references in the first element with an attribute, as `kind:name`.
    fn of(text: &str) -> Vec<String> {
        let doc = parse_xml(text);
        let element = (0..doc.elements.len()).find(|&e| !doc.elements[e].attributes.is_empty()).unwrap();
        (0..doc.elements[element].attributes.len())
            .flat_map(|a| references(&doc, element, a))
            .map(|(kind, span)| format!("{kind:?}:{}", doc.slice(span)))
            .collect()
    }

    #[test]
    fn what_attributes_name() {
        assert_eq!(of("<Frame name=\"A\" inherits=\"B, C  D\" mixin=\",E\"/>"), ["Template:B", "Template:C", "Template:D", "Mixin:E"]);
        assert_eq!(of("<OnLoad function=\" F \" inherit=\"prepend\"/>"), ["Global:F"]);
        assert_eq!(of("<PreClick method=\"M\"/>"), ["Method:M"]);
        assert_eq!(of("<Include file=\"a\\b c.xml\"/>"), ["File:a\\b c.xml"]);
        assert_eq!(of("<Anchor relativeTo=\"UIParent\" relativeKey=\"$parent.Icon\"/>"), ["Global:UIParent", "Key:$parent.Icon"]);
        assert_eq!(of("<KeyValue key=\"k\" value=\"G\" type=\"global\"/>"), ["Global:G"]);
        // The same names elsewhere are plain values.
        assert_eq!(of("<KeyValue key=\"k\" value=\"G\" type=\"string\"/>"), Vec::<String>::new());
        assert_eq!(of("<Texture file=\"Interface\\Icons\\X\" method=\"x\"/>"), Vec::<String>::new());
    }

    #[test]
    fn what_the_cursor_is_on() {
        let text = "<Ui><Frame inherits=\"A, B\" alpha=\"1\"></Frame></Ui>";
        let doc = parse_xml(text);
        let at = |needle: &str| target_at(&doc, text.find(needle).unwrap() + 1);
        let on = |target: Option<Target>| match target {
            Some(Target::Element { span, .. }) => format!("element {} {}", doc.slice(span), span.start),
            Some(Target::Attribute { element, index }) => format!("attribute {}", doc.slice(doc.elements[element].attributes[index].name)),
            Some(Target::Value { .. }) => "value".to_string(),
            Some(Target::Reference { kind, span, .. }) => format!("{kind:?} {}", doc.slice(span)),
            None => "nothing".to_string(),
        };
        assert_eq!(on(at("Frame")), "element Frame 5");
        assert_eq!(on(at("/Frame")), format!("element Frame {}", text.find("</Frame").unwrap() + 2));
        assert_eq!(on(at("inherits")), "attribute inherits");
        assert_eq!(on(target_at(&doc, text.find("A,").unwrap())), "Template A");
        assert_eq!(on(target_at(&doc, text.find("B\"").unwrap() + 1)), "Template B");
        assert_eq!(on(at("1\"")), "value");
        assert_eq!(on(target_at(&doc, 0)), "nothing");
    }

    #[test]
    fn key_paths() {
        let doc = parse_xml("<Ui><Frame name=\"F\"><Layers><Layer><Texture parentKey=\"Icon\"/><FontString><Anchors><Anchor relativeKey=\"\"/></Anchors></FontString></Layer></Layers>\
            <Frames><Button parentKey=\"Close\"><Layers><Layer><Texture parentKey=\"Inner\"/></Layer></Layers></Button></Frames></Frame></Ui>");
        let anchor = (0..doc.elements.len()).find(|&e| doc.name(e) == "Anchor").unwrap();
        let to = |path: &str| match resolve_key(&doc, anchor, path) {
            Some(KeyTarget::Element(e)) => doc.value(e, "parentKey").or(doc.value(e, "name")).unwrap_or("?").to_string(),
            Some(KeyTarget::Member(e, name)) => format!("{}:{name}", doc.name(e)),
            None => "none".to_string(),
        };
        assert_eq!(to("$parent"), "F");
        assert_eq!(to("$parent.Icon"), "Icon");
        assert_eq!(to("$Parent.Close.Inner"), "Inner");
        assert_eq!(to("$parent.Inner"), "Frame:Inner", "another frame's");
        assert_eq!(to("$parent.Title.Text"), "none");
        assert_eq!(to("$parent.$parent"), "none");
    }

    #[test]
    fn finds_the_attribute_at_a_position() {
        let text = "<Ui><Frame name=\"A\" hidden=\"true\"/> </Ui>";
        let doc = parse_xml(text);
        let at = |needle: &str| attribute_at(&doc, text.find(needle).unwrap() + 1).map(|(e, a)| doc.slice(doc.elements[e].attributes[a].name));
        assert_eq!(at("name"), Some("name"));
        assert_eq!(at("true"), Some("hidden"));
        assert_eq!(at("Frame"), None);
        assert_eq!(at(" </Ui>"), None);
        assert_eq!(element_tag_at(&doc, text.find(" </Ui>").unwrap() + 1), None);
    }
}
