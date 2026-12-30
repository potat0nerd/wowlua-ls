//! Automatic WoW API deprecation scanning and stub generation from `wow-ui-source`.
//!
//! Blizzard ships backward-compatibility deprecation shims in `wow-ui-source` Lua files
//! guarded by:
//! ```lua
//! if not GetCVarBool("loadDeprecationFallbacks") then
//!     return;
//! end
//! ```
//!
//! This module discovers every such file across all cloned `wow-ui-source` branches
//! (`live`, `ptr2`, `forever`, `classic`, `classic_era`), respects each AddOn `.toc`'s
//! game-type load conditions (`[AllowLoadGameType ...]`, `[Game]` expansions, etc.),
//! parses the Lua AST to extract deprecated API definitions and replacement hints while
//! skipping in-place backward-compatibility wrappers of still-live APIs, emits stubs for
//! deprecated fallbacks missing from vendor/API docs (`DeprecatedAPI.lua`), and applies
//! per-flavor deprecation metadata onto scanned stub globals.

use super::*;
use crate::ast::{AstNode, Block, Expression, FunctionCall, FunctionDefinition, Statement};
use crate::flavor::{FLAVOR_ALL, FLAVOR_CLASSIC, FLAVOR_CLASSIC_ERA, FLAVOR_FOREVER, RETAIL_GAME};

/// A deprecated WoW API discovered from a `loadDeprecationFallbacks` Lua file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::stub_gen) struct DeprecatedEntry {
    /// Qualified API name (e.g. `"BNIsSelf"`, `"C_SuperTrack.GetNextWaypointForMap"`).
    pub name: String,
    /// Flavors in which this deprecation fallback file loads (bitmask).
    pub deprecated_flavors: u8,
    /// Replacement API name if directly aliased (`Old = New`) or forwarded in a 1-call body.
    pub replacement: Option<String>,
    /// Patch version parsed from the filename when named `Deprecated_12_1_0.lua`.
    pub since_patch: Option<String>,
    /// Parameter names when defined as `function Old(a, b)` or `Old = function(a, b)`.
    pub params: Option<Vec<String>>,
    /// True for callable functions/aliases; false for non-function constants/tables.
    pub is_function: bool,
}

impl DeprecatedEntry {
    /// Human-readable deprecation notice stored on `Function::deprecated_message`.
    pub(in crate::stub_gen) fn message(&self) -> String {
        match (&self.since_patch, &self.replacement) {
            (Some(ver), Some(rep)) => format!("Deprecated in {ver}; use `{rep}` instead."),
            (None, Some(rep)) => format!("Use `{rep}` instead."),
            (Some(ver), None) => format!("Deprecated in {ver}."),
            (None, None) => "Deprecated WoW API (loaded only when loadDeprecationFallbacks is enabled).".to_string(),
        }
    }
}

/// Whether `source` is guarded by Blizzard's `loadDeprecationFallbacks` CVar check.
pub(in crate::stub_gen) fn is_deprecation_fallback_source(source: &str) -> bool {
    source.contains("GetCVarBool(\"loadDeprecationFallbacks\")")
        || source.contains("GetCVarBool('loadDeprecationFallbacks')")
}

/// Extract a dotted patch version from filenames like `Deprecated_12_1_0.lua` -> `"12.1.0"`.
pub(in crate::stub_gen) fn extract_patch_from_filename(filename: &str) -> Option<String> {
    let stem = filename.strip_suffix(".lua").unwrap_or(filename);
    let rest = stem.strip_prefix("Deprecated_")?;
    let mut parts = rest.split('_');
    let major = parts.next()?;
    let minor = parts.next()?;
    let patch = parts.next()?;
    if parts.next().is_some()
        || major.is_empty() || minor.is_empty() || patch.is_empty()
        || !major.bytes().all(|b| b.is_ascii_digit())
        || !minor.bytes().all(|b| b.is_ascii_digit())
        || !patch.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(format!("{major}.{minor}.{patch}"))
}

/// Parse a single `loadDeprecationFallbacks` Lua file and return the deprecated
/// entries it defines.
///
/// In-place backward-compatibility wrappers of still-live APIs — written as:
/// ```lua
/// local originalFoo = C_HousingCatalog.Foo;
/// C_HousingCatalog.Foo = function(...) return originalFoo(...) end
/// ```
/// are detected via the captured-original local binding and excluded.
pub(in crate::stub_gen) fn parse_deprecation_file(source: &str, filename: &str) -> Vec<DeprecatedEntry> {
    if !is_deprecation_fallback_source(source) {
        return Vec::new();
    }
    let since_patch = extract_patch_from_filename(filename);
    let tree = crate::syntax::parser::parse(source);
    let root = crate::syntax::SyntaxNode::new_root(&tree);

    let mut locals: HashSet<String> = HashSet::default();
    let mut captured_originals: HashSet<String> = HashSet::default();
    let mut entries: Vec<DeprecatedEntry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::default();

    let stmts: Vec<Statement<'_>> = root.children().filter_map(Statement::cast).collect();
    walk_deprecation_statements(
        &stmts,
        since_patch.as_deref(),
        &mut locals,
        &mut captured_originals,
        &mut seen,
        &mut entries,
    );
    entries
}

fn walk_deprecation_statements(
    stmts: &[Statement<'_>],
    since_patch: Option<&str>,
    locals: &mut HashSet<String>,
    captured_originals: &mut HashSet<String>,
    seen: &mut HashSet<String>,
    out: &mut Vec<DeprecatedEntry>,
) {
    for &stmt in stmts {
        match stmt {
            Statement::LocalAssign(la) => {
                if let Some(names) = la.name_list() {
                    locals.extend(names.names());
                }
                // Detect `local orig = C_Foo.Bar` so a subsequent `C_Foo.Bar = function(...)`
                // in-place backward-compat wrapper is not misclassified as deprecated.
                if let Some(exprs) = la.expression_list() {
                    for expr in exprs.expressions() {
                        if let Expression::Identifier(ident) = expr
                            && !ident.has_prefix_expr_base()
                            && !ident.has_non_string_bracket_tail()
                        {
                            let qname = strip_g_prefix(&ident.names()).join(".");
                            if !qname.is_empty() {
                                captured_originals.insert(qname);
                            }
                        }
                    }
                }
            }
            Statement::FunctionDefinition(fd) => {
                if fd.is_local() {
                    if let Some(name) = fd.name() {
                        locals.insert(name);
                    }
                    continue;
                }
                let raw_names = if let Some(ident) = fd.identifier() {
                    if ident.has_prefix_expr_base() || ident.has_non_string_bracket_tail() {
                        continue;
                    }
                    ident.names()
                } else if let Some(name) = fd.name() {
                    vec![name]
                } else {
                    continue;
                };
                if raw_names.is_empty() || locals.contains(&raw_names[0]) {
                    continue;
                }
                let names = strip_g_prefix(&raw_names);
                if names.is_empty() || names[0] == "Enum" {
                    continue;
                }
                let qname = names.join(".");
                if captured_originals.contains(&qname) || !seen.insert(qname.clone()) {
                    continue;
                }
                let params = extract_func_params(fd);
                let replacement = extract_forwarding_replacement(fd, locals, &qname);
                out.push(DeprecatedEntry {
                    name: qname,
                    deprecated_flavors: 0,
                    replacement,
                    since_patch: since_patch.map(str::to_string),
                    params: Some(params),
                    is_function: true,
                });
            }
            Statement::Assign(assign) => {
                let (Some(vars), Some(exprs)) = (assign.variable_list(), assign.expression_list()) else { continue };
                let idents = vars.identifiers();
                let values = exprs.expressions();
                if idents.len() != 1 || values.len() != 1 {
                    continue;
                }
                if idents[0].has_prefix_expr_base() || idents[0].has_non_string_bracket_tail() {
                    continue;
                }
                let raw_names = idents[0].names();
                if raw_names.is_empty() || locals.contains(&raw_names[0]) {
                    continue;
                }
                let names = strip_g_prefix(&raw_names);
                if names.is_empty() || names[0] == "Enum" {
                    continue;
                }
                let qname = names.join(".");
                if captured_originals.contains(&qname) {
                    continue;
                }
                match values[0] {
                    Expression::Function(fd) => {
                        if !seen.insert(qname.clone()) {
                            continue;
                        }
                        let params = extract_func_params(fd);
                        let replacement = extract_forwarding_replacement(fd, locals, &qname);
                        out.push(DeprecatedEntry {
                            name: qname,
                            deprecated_flavors: 0,
                            replacement,
                            since_patch: since_patch.map(str::to_string),
                            params: Some(params),
                            is_function: true,
                        });
                    }
                    Expression::Identifier(rhs_ident) => {
                        if rhs_ident.has_prefix_expr_base() || rhs_ident.has_non_string_bracket_tail() {
                            continue;
                        }
                        let rhs_raw = rhs_ident.names();
                        if rhs_raw.is_empty() || locals.contains(&rhs_raw[0]) {
                            continue;
                        }
                        let rhs_names = strip_g_prefix(&rhs_raw);
                        if rhs_names.is_empty() {
                            continue;
                        }
                        let rhs = rhs_names.join(".");
                        if rhs == qname || !seen.insert(qname.clone()) {
                            continue;
                        }
                        let is_constant = is_all_caps_name(names.last().map_or("", String::as_str))
                            || rhs.starts_with("Constants.")
                            || rhs.starts_with("Enum.")
                            || rhs.contains("Constants.");
                        out.push(DeprecatedEntry {
                            name: qname,
                            deprecated_flavors: 0,
                            replacement: Some(rhs),
                            since_patch: since_patch.map(str::to_string),
                            params: None,
                            is_function: !is_constant,
                        });
                    }
                    _ => {}
                }
            }
            Statement::Do(do_group) => {
                if let Some(block) = do_group.block() {
                    let mut inner_locals = locals.clone();
                    let inner_stmts = block.statements();
                    walk_deprecation_statements(
                        &inner_stmts,
                        since_patch,
                        &mut inner_locals,
                        captured_originals,
                        seen,
                        out,
                    );
                }
            }
            Statement::If(if_chain) => {
                for branch in if_chain.if_branches() {
                    if let Some(block) = branch.block() {
                        let mut inner_locals = locals.clone();
                        let inner_stmts = block.statements();
                        walk_deprecation_statements(
                            &inner_stmts,
                            since_patch,
                            &mut inner_locals,
                            captured_originals,
                            seen,
                            out,
                        );
                    }
                }
                if let Some(else_branch) = if_chain.else_branch()
                    && let Some(block) = else_branch.block()
                {
                    let mut inner_locals = locals.clone();
                    let inner_stmts = block.statements();
                    walk_deprecation_statements(
                        &inner_stmts,
                        since_patch,
                        &mut inner_locals,
                        captured_originals,
                        seen,
                        out,
                    );
                }
            }
            _ => {}
        }
    }
}

fn strip_g_prefix(names: &[String]) -> &[String] {
    if names.len() >= 2 && names[0] == "_G" {
        &names[1..]
    } else {
        names
    }
}

fn is_all_caps_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().any(|b| b.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

fn extract_func_params(fd: FunctionDefinition<'_>) -> Vec<String> {
    let Some(pl) = fd.params() else { return Vec::new() };
    let mut params = pl.parameters();
    if pl.ellipsis() {
        params.push("...".to_string());
    }
    params
}

/// If `fd`'s body is a single statement that directly forwards to another API call
/// (`return C_New.Foo(...)` or `C_New.Foo(...)`), return that target's qualified name.
fn extract_forwarding_replacement(
    fd: FunctionDefinition<'_>,
    locals: &HashSet<String>,
    self_name: &str,
) -> Option<String> {
    let block: Block<'_> = fd.block()?;
    let stmts = block.statements();
    if stmts.len() != 1 {
        return None;
    }
    let call: FunctionCall<'_> = match stmts[0] {
        Statement::Return(ret) => {
            let exprs = ret.expression_list()?.expressions();
            if exprs.len() != 1 {
                return None;
            }
            match exprs[0] {
                Expression::FunctionCall(c) => c,
                _ => return None,
            }
        }
        Statement::FunctionCall(c) => c,
        _ => return None,
    };
    let ident = call.identifier()?;
    if ident.has_prefix_expr_base() || ident.has_non_string_bracket_tail() {
        return None;
    }
    let raw = ident.names();
    if raw.is_empty() || locals.contains(&raw[0]) {
        return None;
    }
    let names = strip_g_prefix(&raw);
    if names.is_empty() {
        return None;
    }
    let target = names.join(".");
    if target == self_name
        || matches!(
            target.as_str(),
            "unpack" | "select" | "pairs" | "ipairs" | "type" | "tonumber" | "tostring" | "error" | "assert" | "pcall"
        )
    {
        return None;
    }
    Some(target)
}

/// Scan all `loadDeprecationFallbacks` Lua files in one `wow-ui-source` branch,
/// respecting each AddOn `.toc`'s game-type load conditions and excluding any API
/// that is still documented as live in `live_documented`.
pub(in crate::stub_gen) fn scan_branch_deprecations(
    ui_dir: &Path,
    branch_flavor: u8,
    live_documented: &HashSet<String>,
) -> HashMap<String, DeprecatedEntry> {
    let interface_dir = ui_dir.join("Interface");
    if !interface_dir.is_dir() {
        return HashMap::default();
    }
    let mut lua_files = Vec::new();
    collect_lua_paths(&interface_dir, &mut lua_files);
    lua_files.sort();

    let mut toc_cache: HashMap<PathBuf, crate::config::ProjectConfigs> = HashMap::default();
    let mut result: HashMap<String, DeprecatedEntry> = HashMap::default();

    for path in lua_files {
        let Ok(content) = std::fs::read_to_string(&path) else { continue };
        if !is_deprecation_fallback_source(&content) {
            continue;
        }
        let file_flavor = deprecation_file_flavor(&path, &interface_dir, &mut toc_cache);
        let effective = file_flavor & branch_flavor;
        if effective == 0 {
            continue;
        }
        let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        for mut entry in parse_deprecation_file(&content, filename) {
            if live_documented.contains(&entry.name) {
                continue;
            }
            entry.deprecated_flavors = effective;
            result
                .entry(entry.name.clone())
                .and_modify(|existing| {
                    existing.deprecated_flavors |= entry.deprecated_flavors;
                    if existing.replacement.is_none() {
                        existing.replacement = entry.replacement.clone();
                    }
                    if existing.since_patch.is_none() {
                        existing.since_patch = entry.since_patch.clone();
                    }
                    if existing.params.is_none() {
                        existing.params = entry.params.clone();
                    }
                    existing.is_function |= entry.is_function;
                })
                .or_insert(entry);
        }
    }
    result
}

/// Determine the flavor mask on which a deprecation Lua file loads by consulting
/// its enclosing AddOn `.toc` file(s), with a path-component fallback for files
/// under `Classic/` or `Mainline/` subdirectories.
fn deprecation_file_flavor(
    file_path: &Path,
    interface_dir: &Path,
    toc_cache: &mut HashMap<PathBuf, crate::config::ProjectConfigs>,
) -> u8 {
    let mut dir = file_path.parent();
    while let Some(d) = dir {
        if d == interface_dir || !d.starts_with(interface_dir) {
            break;
        }
        let has_toc = std::fs::read_dir(d)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| e.path().extension().is_some_and(|ext| ext == "toc"));
        if has_toc {
            let configs = toc_cache.entry(d.to_path_buf()).or_insert_with(|| {
                let mut c = crate::config::ProjectConfigs::default();
                c.try_load_toc(d);
                c
            });
            if let Some(mask) = configs.raw_toc_file_flavors(file_path) {
                return mask;
            }
            // Listed with FLAVOR_ALL (not restricted in `toc_file_flavors`), or
            // not restricted by TOC — apply path-component hint if present.
            break;
        }
        dir = d.parent();
    }
    if file_path.components().any(|c| c.as_os_str() == "Classic") {
        FLAVOR_CLASSIC | FLAVOR_CLASSIC_ERA
    } else if file_path.components().any(|c| c.as_os_str() == "Mainline") {
        RETAIL_GAME | FLAVOR_FOREVER
    } else {
        FLAVOR_ALL
    }
}

/// Merge per-branch deprecation maps in priority order (first branch's metadata
/// wins; `deprecated_flavors` is unioned across all branches).
pub(in crate::stub_gen) fn merge_branch_deprecations(
    branches: Vec<HashMap<String, DeprecatedEntry>>,
) -> HashMap<String, DeprecatedEntry> {
    let mut merged: HashMap<String, DeprecatedEntry> = HashMap::default();
    for branch in branches {
        for (name, entry) in branch {
            merged
                .entry(name)
                .and_modify(|existing| {
                    existing.deprecated_flavors |= entry.deprecated_flavors;
                    if existing.replacement.is_none() {
                        existing.replacement = entry.replacement.clone();
                    }
                    if existing.since_patch.is_none() {
                        existing.since_patch = entry.since_patch.clone();
                    }
                    if existing.params.is_none() {
                        existing.params = entry.params.clone();
                    }
                    existing.is_function |= entry.is_function;
                })
                .or_insert(entry);
        }
    }
    merged
}

/// Generate `DeprecatedAPI.lua` stubs for deprecated functions that do not already
/// have a stub in vendor, override, or other generated files.
///
/// When a deprecated entry aliases a Blizzard-documented function (`Old = New`),
/// the target's `@param` and `@return` annotations are copied onto the stub so
/// call sites remain fully type-checked while emitting `deprecated`.
pub(in crate::stub_gen) fn generate_deprecated_api_stubs(
    deprecations: &HashMap<String, DeprecatedEntry>,
    existing_names: &HashSet<String>,
    blizzard_docs: &BlizzardApiDocs,
    known_enums: &HashSet<String>,
) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    writeln!(out, "---@meta _").unwrap();
    writeln!(out, "-- Deprecated WoW API fallbacks (auto-generated from wow-ui-source loadDeprecationFallbacks files)").unwrap();
    writeln!(out).unwrap();

    let doc_by_name: HashMap<String, &BlizzardFunction> = blizzard_docs
        .functions
        .iter()
        .map(|f| (f.qualified_name(), f))
        .collect();

    let mut missing: Vec<&DeprecatedEntry> = deprecations
        .values()
        .filter(|dep| dep.is_function && !existing_names.contains(&dep.name))
        .collect();
    missing.sort_by(|a, b| a.name.cmp(&b.name));

    // Declare any namespace table (e.g. `C_OldNamespace = {}`) not already defined.
    let mut namespaces: Vec<&str> = missing
        .iter()
        .filter_map(|dep| dep.name.split_once('.').map(|(ns, _)| ns))
        .filter(|ns| !existing_names.contains(*ns))
        .collect();
    namespaces.sort_unstable();
    namespaces.dedup();
    for ns in &namespaces {
        writeln!(out, "{ns} = {{}}").unwrap();
    }
    if !namespaces.is_empty() {
        writeln!(out).unwrap();
    }

    for dep in &missing {
        let msg = dep.message();
        writeln!(out, "---@deprecated {msg}").unwrap();
        if let Some(target_name) = &dep.replacement
            && let Some(target_fn) = doc_by_name.get(target_name.as_str())
        {
            for arg in &target_fn.arguments {
                let typ = resolve_blizzard_param_type(arg, known_enums);
                if arg.nilable {
                    writeln!(out, "---@param {}? {}", arg.name, typ).unwrap();
                } else {
                    writeln!(out, "---@param {} {}", arg.name, typ).unwrap();
                }
            }
            for ret in &target_fn.returns {
                let typ = resolve_blizzard_param_type(ret, known_enums);
                if ret.nilable || target_fn.may_return_nothing {
                    writeln!(out, "---@return {}? {}", typ, ret.name).unwrap();
                } else {
                    writeln!(out, "---@return {} {}", typ, ret.name).unwrap();
                }
            }
            let params: Vec<&str> = target_fn.arguments.iter().map(|a| a.name.as_str()).collect();
            writeln!(out, "function {}({}) end", dep.name, params.join(", ")).unwrap();
        } else {
            let params_str = match &dep.params {
                Some(params) => params.join(", "),
                None => "...".to_string(),
            };
            writeln!(out, "function {}({}) end", dep.name, params_str).unwrap();
        }
        writeln!(out).unwrap();
    }

    log::info!("  DeprecatedAPI: {} fallback function stubs generated", missing.len());
    out
}

/// Apply per-flavor deprecation flags and messages from `deprecations` onto all
/// matching scanned stub functions and methods.
pub(in crate::stub_gen) fn apply_deprecation_data(
    globals: &mut [crate::annotations::ExternalGlobal],
    deprecations: &HashMap<String, DeprecatedEntry>,
) {
    use crate::annotations::ExternalGlobalKind;
    if deprecations.is_empty() {
        return;
    }
    let mut marked = 0usize;
    for g in globals.iter_mut() {
        let fqn = match &g.kind {
            ExternalGlobalKind::Function => g.name.clone(),
            ExternalGlobalKind::Method(intermediates, method, _) => {
                if intermediates.is_empty() {
                    format!("{}.{method}", g.name)
                } else {
                    format!("{}.{}.{method}", g.name, intermediates.join("."))
                }
            }
            _ => continue,
        };
        let Some(dep) = deprecations.get(&fqn) else { continue };
        // Preserve prior vendor/override `@deprecated` flavor origin before OR-ing
        // in branch-discovered deprecation flavors so we never narrow an existing mark.
        if g.deprecated && g.deprecated_flavors == 0 {
            g.deprecated_flavors = crate::flavor::DEPRECATION_ORIGIN_FLAVORS;
        }
        g.deprecated = true;
        g.deprecated_flavors |= dep.deprecated_flavors;
        if g.deprecated_message.is_none() {
            g.deprecated_message = Some(dep.message());
        }
        if g.flavors != 0 {
            g.flavors |= dep.deprecated_flavors;
        } else if g.source_path.as_ref().and_then(|p| p.file_name()).is_some_and(|n| n == "DeprecatedAPI.lua") {
            g.flavors = dep.deprecated_flavors;
        }
        marked += 1;
    }
    log::debug!("  Applied deprecation metadata to {marked} stub function(s)");
}
