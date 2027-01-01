# UI XML support

Editing support for a WoW addon's `.xml` files: lint, format, hover, completion, go-to-definition. (What Lua learns from
XML is the workspace scan, `xml_scan.rs`, and older.) User docs: `docs/guide/xml-files.md`.

## Files

| File | Holds |
|---|---|
| `crates/wowlua_lsp/src/xml/parse.rs` | `XmlDocument`: an error-tolerant tree with exact positions |
| `xml/schema.rs`, `xml/ui-schema.json` | which elements, attributes and values each client takes |
| `xml/target.rs` | what the cursor is on, what a name refers to, and the Lua that resolves it |
| `xml/diagnostics.rs` | the lint rules (codes are in `wowlua_analysis`'s `CATALOG`, like any) |
| `xml/completion.rs`, `xml/docs.rs` | completions; descriptions of the common elements and attributes |
| `xml/format.rs` | the formatter |
| `xml/suppress.rs` | where a comment that turns a diagnostic off goes |
| `lsp/main_loop/xml_documents.rs` | the LSP side, for an open document |
| `src/cli/check.rs`, `src/cli/format.rs` | `check` covers XML; `format` formats Lua and XML files |

## Rules

- **No false alarms.** A rule that fires on a working addon is worse than a missing one. What can't be decided isn't
  reported: names that aren't identifiers, and methods of a frame that isn't known through and through (`Known`), down
  to what its templates mix in, its `KeyValue`s and its `<OnLoad>`. Try a new rule on a folder of installed addons, where every finding has to be a real mistake, and on
  wow-ui-source, which has none that the schema knows.
- **Only WoW XML.** `XmlDocument::kind` is the root element's: `<Ui>` or `<Bindings>`. Everything else gets no answer,
  also from `check` and `format`, and the JetBrains plugin doesn't send it (`WowUiXmlMatcher`).
- **Two parsers.** The scan uses `quick_xml`, which stops at the first mistake. `parse_xml` keeps a tree for text being
  typed: a half-written tag costs that tag alone, and a value without a closing quote ends with its line.
- **Names are the Lua engine's to resolve.** A name becomes a line of Lua that says the same (`LuaQuery`: `local _ = Name`,
  `---@type A & B`, `object.Method`), analyzed as a file of the addon. Don't add a second resolver.
- **The schema is Blizzard's** (`UI.xsd`), as data. `regenerate-stubs` writes `ui-schema.json` from each wow-ui-source
  branch (`stub_gen/ui_schema.rs`), one schema per set of flavors that share it. A problem is reported only if the schemas
  of all the addon's flavors have it.
- **What the client does** (tried in game on 12.2.0, with an addon holding one mistake per file, by what it writes to
  `Logs/FrameXML.log` and what the frames turn out as):
  - A file that isn't well-formed isn't loaded at all. That takes little: a bare `&`, an entity XML doesn't have
    (`&nbsp;`), `--` in a comment, an attribute given twice. Hence `xml-syntax` is the one error.
  - Anything else costs its own element or attribute, and the rest loads: an unknown or misplaced element with all in it,
    an unknown attribute, a template, mixin, function, method or file that doesn't exist. All logged, none shown.
  - A value it can't read isn't even logged: a bad enumeration value or number is the default, and `1` is true for
    a boolean, as the schema says, but not for a frame's `hidden` and `virtual`, which have to be `true`. Some attributes of other elements (`drawLayer` on a `<Frame>`,
    `justifyH` on an `<EditBox>`) are ignored silently too.
  - Element, attribute, template and font names and enumeration values match in any case; mixin names don't. Lists split
    at commas and spaces.
  - What is created as the file is read (a frame outside any template, a child of one, a font) needs its template
    declared above it. Inside a template, the lookup waits until something is created from that.
  - A `<Script>`/`<Include>` file is looked up beside the XML file, then from the addon's folder
    (`config::xml_file_path`, which TOC flavors follow too). A virtual `<Font>` is a global.
- **Formatting** changes whitespace inside lines only, and `says_the_same` checks the result. Inline Lua moves as a block,
  and not at all if it has a multi-line string.
- An open document is `Document::xml`, re-parsed on demand (`apply_markup_edits`) and never in the Lua pipeline
  (`is_markup`). Parsing it for a request leaves it `dirty`: the reanalysis is when push-only clients get diagnostics.
  A rebuild changes what its names mean, so push-only clients get its diagnostics again then.

## Not there

A script the widget doesn't have (`<OnClick>` in a `<Frame>`, which the client rejects): the stubs don't say which widget
has which. A `relativeTo` or `relativeKey` that leads nowhere, which Blizzard's own files have too.

Hover and completion inside inline Lua, find references and rename from XML, and unsaved XML reaching Lua.
