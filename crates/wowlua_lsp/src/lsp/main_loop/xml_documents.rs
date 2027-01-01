//! Open UI XML documents (`crate::xml`): diagnostics, hover, go-to-definition and
//! completion.

use lsp_types::CompletionItemKind;

use super::handlers::{definition_results_to_locations, lua_hover};
use super::*;
use crate::xml::completion::{completions, describe, Item, ItemKind};
use crate::xml::schema::schemas_for;
use crate::xml::target::{declaration, lua_query, lua_type, resolve_key, target_at, KeyTarget, LuaQuery, Reference, Target};
use crate::xml::{docs, parse_xml, run_diagnostics, Span, Workspace, XmlDocument};

impl Document {
    /// An open `.xml` document. One that isn't a WoW addon's is kept as well, and gets
    /// no answers: what it is can change as it's typed.
    pub(super) fn of_xml(text: String, ws_generation: u64) -> Document {
        Document {
            xml: Some(parse_xml(&text)), text, pending_text: None, tree: None, analysis: None, toc: None,
            plugin_diags: Vec::new(), dirty: false, ws_generation, pending_line_delta: None,
            pending_edit_map: None, cached_diagnostics: None, stub_open_seq: 0, failure: None, ignored: false,
        }
    }

    /// Whether this is a `.toc` or `.xml` document: parsed in no time, and never
    /// analyzed.
    pub(super) fn is_markup(&self) -> bool {
        self.toc.is_some() || self.xml.is_some()
    }

    /// Parse the text typed since a `.toc` or `.xml` document was last parsed. The
    /// reanalysis the edit is due stays due: that is when a push-only client gets its
    /// diagnostics, and until then the ones shown are shifted by the pending edits.
    pub(super) fn apply_markup_edits(&mut self) {
        if !self.is_markup() {
            return;
        }
        let Some(text) = self.pending_text.take() else { return };
        if self.toc.is_some() {
            self.toc = Some(crate::toc::parse_toc(&text));
        } else {
            self.xml = Some(parse_xml(&text));
        }
        self.text = text;
    }
}

pub(super) fn xml_document_diagnostics(uri: &lsp_types::Uri, xml: &XmlDocument, ws: &WorkspaceState) -> Vec<lsp_types::Diagnostic> {
    let Some(path) = uri_to_abs_path(uri) else { return Vec::new() };
    let workspace = Workspace { pre_globals: &ws.pre_globals, configs: &ws.configs, path: &path };
    let found = contain(Some(&path), Task::Diagnostics, || run_diagnostics(xml, &workspace)).unwrap_or_default();
    let numbers = crate::lsp::SafeLinePositions::new(&xml.text);
    found.into_iter().map(|d| lsp_types::Diagnostic {
        range: numbers.lsp_range(d.span.start, d.span.end, use_utf8()),
        severity: Some(d.severity),
        code: Some(NumberOrString::String(d.code.to_string())),
        source: Some("wowlua_ls".to_string()),
        message: d.message,
        ..Default::default()
    }).collect()
}

/// A position in an open XML document, and what it is read against.
struct Query<'a> {
    uri: &'a lsp_types::Uri,
    path: PathBuf,
    xml: &'a XmlDocument,
    offset: usize,
    documents: &'a HashMap<String, Document>,
    ws: &'a WorkspaceState,
}

/// Runs `f` for `position` in `uri`'s document, once what was typed in it is parsed.
fn with_query<R>(
    documents: &mut HashMap<String, Document>,
    ws: &WorkspaceState,
    uri: &lsp_types::Uri,
    position: Position,
    f: impl FnOnce(&Query) -> Option<R>,
) -> Option<R> {
    let key = uri.to_string();
    documents.get_mut(&key)?.apply_markup_edits();
    let documents = &*documents;
    let xml = documents.get(&key)?.xml.as_ref()?;
    let path = uri_to_abs_path(uri)?;
    if ws.configs.is_ignored(&path) {
        return None;
    }
    let offset = crate::lsp::lsp_position_to_offset(&xml.text, position.line, position.character, use_utf8()) as usize;
    f(&Query { uri, path, xml, offset, documents, ws })
}

impl Query<'_> {
    fn workspace(&self) -> Workspace<'_> {
        Workspace { pre_globals: &self.ws.pre_globals, configs: &self.ws.configs, path: &self.path }
    }

    /// The analysis of a line of Lua that says what the XML does.
    fn analyze(&self, query: &LuaQuery) -> (SyntaxTree, AnalysisResult) {
        let tree = parse_lua(&query.text);
        let analysis = analyze_path_parsed(&self.path, &self.ws.pre_globals, &self.ws.configs, &tree);
        (tree, analysis)
    }

    fn range(&self, span: Span) -> Range {
        crate::lsp::SafeLinePositions::new(&self.xml.text).lsp_range(span.start, span.end, use_utf8())
    }

    fn hover_lua(&self, query: &LuaQuery, span: Span) -> Option<Hover> {
        let (tree, analysis) = self.analyze(query);
        let hover = analysis.hover_at(&tree, query.offset as u32)?;
        Some(Hover { range: Some(self.range(span)), ..lua_hover(&hover, &analysis, self.uri, &query.text, self.documents) })
    }

    fn hover_text(&self, title: String, text: Vec<String>, span: Span) -> Option<Hover> {
        let value = std::iter::once(title).chain(text).collect::<Vec<_>>().join("\n\n");
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent { kind: MarkupKind::Markdown, value }),
            range: Some(self.range(span)),
        })
    }

    fn hover(&self) -> Option<Hover> {
        self.xml.kind()?;
        let xml = self.xml;
        match target_at(xml, self.offset)? {
            Target::Element { element, span } => self.hover_element(element, span),
            Target::Attribute { element, index } => self.hover_attribute(element, index, xml.elements[element].attributes[index].name),
            Target::Value { element, index } => self.hover_attribute(element, index, xml.elements[element].attributes[index].value?),
            Target::Reference { element, kind, span } => {
                let name = xml.slice(span);
                if kind == Reference::File {
                    let file = crate::xml::diagnostics::referenced_file(&self.path, name)?;
                    let shown = self.ws.roots.iter().find_map(|root| file.strip_prefix(root).ok()).unwrap_or(&file);
                    return self.hover_text(format!("`{}`", shown.display()), Vec::new(), span);
                }
                if kind == Reference::Key {
                    return match resolve_key(xml, element, self.key_at(span))? {
                        KeyTarget::Element(target) => {
                            let named = xml.value(target, "parentKey").or(xml.value(target, "name")).map_or(String::new(), |name| format!(" `{name}`"));
                            self.hover_text(format!("**{}**{named}", xml.name(target)), Vec::new(), span)
                        }
                        KeyTarget::Member(of, member) => self.hover_lua(&LuaQuery::member(&lua_type(xml, of, &self.workspace())?, &member), span),
                    };
                }
                self.hover_lua(&lua_query(xml, element, kind, name, &self.workspace())?, span)
            }
        }
    }

    fn hover_element(&self, element: usize, span: Span) -> Option<Hover> {
        let name = self.xml.name(element);
        let schemas = schemas_for(self.ws.configs.addon_flavors_for(&self.path));
        let doc = docs::element(name).map(str::to_string);
        // What an object is, to Lua, says most of it.
        let object = lua_type(self.xml, element, &self.workspace()).map(|of| format!("Creates a `{of}`."));
        let places = schemas.iter().map(|schema| schema.parents_of(name)).max_by_key(Vec::len).unwrap_or_default();
        let goes = (object.is_none() && (1..=3).contains(&places.len()))
            .then(|| format!("Goes in {}.", places.iter().map(|p| format!("`<{p}>`")).collect::<Vec<_>>().join(", ")));
        let text: Vec<String> = doc.into_iter().chain(object).chain(goes).collect();
        if text.is_empty() && !schemas.iter().any(|schema| schema.has_element(name)) {
            return None;
        }
        self.hover_text(format!("**<{name}>**"), text, span)
    }

    fn hover_attribute(&self, element: usize, index: usize, span: Span) -> Option<Hover> {
        let (tag, attribute) = (self.xml.name(element), self.xml.slice(self.xml.elements[element].attributes[index].name));
        let doc = docs::attribute(tag, attribute).map(str::to_string);
        let rule = schemas_for(self.ws.configs.addon_flavors_for(&self.path)).into_iter().find_map(|schema| {
            let kind = crate::xml::diagnostics::element_types(self.xml, schema)[element].or_else(|| schema.root(tag))?;
            let (name, rule) = schema.element_type(kind)?.attribute(attribute)?;
            let values = schema.values(&rule.kind).map(|values| values.iter().map(|v| format!("`{v}`")).collect::<Vec<_>>().join(", "));
            Some((name, describe(rule), values))
        });
        match rule {
            Some((name, described, values)) => self.hover_text(format!("**{name}**: {described}"), doc.into_iter().chain(values).collect(), span),
            None => self.hover_text(format!("**{attribute}**"), vec![doc?], span),
        }
    }

    /// The path of a key up to the end of the segment the cursor is on.
    fn key_at(&self, span: Span) -> &str {
        let text = self.xml.slice(span);
        let cursor = self.offset.saturating_sub(span.start).min(text.len());
        &text[..text[cursor..].find('.').map_or(text.len(), |i| cursor + i)]
    }

    fn definition(&self) -> Vec<Location> {
        let Some(Target::Reference { element, kind, span }) = self.xml.kind().and_then(|_| target_at(self.xml, self.offset)) else {
            return Vec::new();
        };
        let name = self.xml.slice(span);
        let here = |element: usize| {
            let named = ["parentKey", "name"].into_iter().find_map(|attribute| self.xml.attribute(element, attribute)?.value);
            Location { uri: self.uri.clone(), range: self.range(named.unwrap_or(self.xml.elements[element].name)) }
        };
        match kind {
            Reference::File => crate::xml::diagnostics::referenced_file(&self.path, name)
                .and_then(|file| Some(Location { uri: abs_path_to_uri(&normalized(&file))?, range: Range::default() }))
                .into_iter().collect(),
            Reference::Key => match resolve_key(self.xml, element, self.key_at(span)) {
                Some(KeyTarget::Element(target)) => vec![here(target)],
                Some(KeyTarget::Member(of, member)) => lua_type(self.xml, of, &self.workspace())
                    .map_or(Vec::new(), |of| self.lua_definitions(&LuaQuery::member(&of, &member))),
                None => Vec::new(),
            },
            Reference::Template | Reference::Global if declaration(self.xml, name).is_some() => {
                declaration(self.xml, name).map(|target| {
                    let named = self.xml.attribute(target, "name").and_then(|a| a.value);
                    Location { uri: self.uri.clone(), range: self.range(named.unwrap_or(self.xml.elements[target].name)) }
                }).into_iter().collect()
            }
            _ => lua_query(self.xml, element, kind, name, &self.workspace())
                .map_or(Vec::new(), |query| self.lua_definitions(&query)),
        }
    }

    fn lua_definitions(&self, query: &LuaQuery) -> Vec<Location> {
        let (tree, analysis) = self.analyze(query);
        let found = analysis.definitions_at(&tree, query.offset as u32);
        let numbers = crate::lsp::SafeLinePositions::new(&query.text);
        let mut resolver = LocationResolver::with_documents(self.documents);
        // A place in the line of Lua isn't one in the document.
        let found: Vec<DefinitionResult> = found.into_iter().filter(|d| matches!(d, DefinitionResult::External(_))).collect();
        let mut locations = definition_results_to_locations(&found, self.uri, &numbers, &analysis, &mut resolver);
        let name = query.text[query.offset..].split(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or_default();
        for location in &mut locations {
            self.point_at_declaration(location, name);
        }
        locations
    }

    /// The scan knows which tag of an XML file declares a name, not where the name is in
    /// it: move a location there.
    fn point_at_declaration(&self, location: &mut Location, name: &str) {
        let Some(path) = uri_to_abs_path(&location.uri).filter(|path| is_xml_extension(path)) else { return };
        let open = self.documents.get(&location.uri.to_string()).map(|doc| doc.pending_text.clone().unwrap_or_else(|| doc.text.clone()));
        let Some(text) = open.or_else(|| crate::syntax::read_source_file(&path).ok()) else { return };
        let xml = parse_xml(&text);
        let line = crate::lsp::lsp_position_to_offset(&text, location.range.start.line, 0, use_utf8()) as usize;
        let value = |attribute: &str| {
            (0..xml.elements.len())
                .filter(|&e| xml.value(e, attribute) == Some(name))
                .min_by_key(|&e| xml.elements[e].open.end.abs_diff(line))
                .and_then(|e| xml.attribute(e, attribute)?.value)
        };
        if let Some(span) = value("name").or_else(|| value("parentKey")) {
            location.range = crate::lsp::SafeLinePositions::new(&text).lsp_range(span.start, span.end, use_utf8());
        }
    }

    fn completions(&self, snippets: bool) -> lsp_types::CompletionList {
        let methods_of = |query: LuaQuery| {
            let (tree, analysis) = self.analyze(&query);
            analysis.completions_at(&tree, query.offset as u32, &query.text, Snippets::from_enabled(false), CallSnippets::from_enabled(false))
                .unwrap_or_default().into_iter()
                .filter(|item| matches!(item.kind, Some(CompletionItemKind::METHOD | CompletionItemKind::FUNCTION)))
                .map(|item| item.label)
                .collect()
        };
        let found = completions(self.xml, self.offset, &self.workspace(), snippets, &methods_of);
        lsp_types::CompletionList {
            is_incomplete: found.incomplete,
            items: found.items.into_iter().map(|item| self.completion_item(item)).collect(),
        }
    }

    fn completion_item(&self, item: Item) -> lsp_types::CompletionItem {
        lsp_types::CompletionItem {
            kind: Some(match item.kind {
                ItemKind::Element | ItemKind::Template => CompletionItemKind::CLASS,
                ItemKind::Attribute => CompletionItemKind::PROPERTY,
                ItemKind::Value => CompletionItemKind::VALUE,
                ItemKind::Mixin => CompletionItemKind::MODULE,
                ItemKind::Function => CompletionItemKind::FUNCTION,
                ItemKind::File => CompletionItemKind::FILE,
                ItemKind::Key => CompletionItemKind::FIELD,
            }),
            sort_text: Some(format!("{}{}", item.rank, item.label)),
            label: item.label,
            detail: item.detail,
            documentation: item.documentation.map(|value| lsp_types::Documentation::MarkupContent(MarkupContent { kind: MarkupKind::Markdown, value })),
            insert_text_format: item.snippet.then_some(lsp_types::InsertTextFormat::SNIPPET),
            text_edit: Some(lsp_types::CompletionTextEdit::Edit(lsp_types::TextEdit { range: self.range(item.replace), new_text: item.insert })),
            ..Default::default()
        }
    }
}

/// `path` without the `..` it climbs by.
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

pub(super) fn is_xml_extension(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml"))
}

/// Whether `uri` is an open XML document.
pub(super) fn is_xml_document(documents: &HashMap<String, Document>, uri: &lsp_types::Uri) -> bool {
    documents.get(&uri.to_string()).is_some_and(|doc| doc.xml.is_some())
}

pub(super) fn xml_hover(documents: &mut HashMap<String, Document>, ws: &WorkspaceState, uri: &lsp_types::Uri, position: Position) -> Option<Hover> {
    with_query(documents, ws, uri, position, |query| query.hover())
}

pub(super) fn xml_definition(documents: &mut HashMap<String, Document>, ws: &WorkspaceState, uri: &lsp_types::Uri, position: Position) -> GotoDefinitionResponse {
    GotoDefinitionResponse::Array(with_query(documents, ws, uri, position, |query| Some(query.definition())).unwrap_or_default())
}

pub(super) fn xml_completions(
    documents: &mut HashMap<String, Document>,
    ws: &WorkspaceState,
    uri: &lsp_types::Uri,
    position: Position,
    snippets: bool,
) -> lsp_types::CompletionList {
    with_query(documents, ws, uri, position, |query| Some(query.completions(snippets))).unwrap_or_default()
}

/// Send every open XML document's diagnostics to a client that doesn't ask for them:
/// what its names refer to has changed.
pub(super) fn push_xml_diagnostics(connection: &Connection, documents: &mut HashMap<String, Document>, ws: &WorkspaceState) {
    for (uri, doc) in documents.iter_mut().filter(|(_, doc)| doc.xml.is_some()) {
        if let Ok(uri) = lsp_types::Uri::from_str(uri) {
            push_fresh_diagnostics(connection, &uri, doc, ws);
        }
    }
}
