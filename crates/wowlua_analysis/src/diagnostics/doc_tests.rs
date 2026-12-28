//! Holds the places that document the diagnostics to the catalog: a code added to
//! it, turned off by default or given another severity shows up in all of them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{CATALOG, DEFAULT_DISABLED_CODES, DiagnosticSeverity, SYNTAX_CODE};

/// What the docs say of a diagnostic: its severity, and whether it's off by default.
type Described = BTreeMap<String, (&'static str, bool)>;

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// What the catalog says of each diagnostic.
fn catalog() -> Described {
    let severity = |severity: DiagnosticSeverity| match severity {
        DiagnosticSeverity::ERROR => "Error",
        DiagnosticSeverity::WARNING => "Warning",
        _ => "Hint",
    };
    CATALOG.iter()
        .map(|def| (def.code.to_string(), (severity(def.severity), DEFAULT_DISABLED_CODES.contains(&def.code))))
        .chain([(SYNTAX_CODE.to_string(), ("Error", false))])
        .collect()
}

/// The codes `text` names in backticks.
fn codes(text: &str) -> impl Iterator<Item = String> {
    let known = catalog();
    text.split('`').skip(1).step_by(2).filter(move |word| known.contains_key(*word)).map(str::to_string)
}

/// Which codes differ between what a page says and what the catalog does, spelled
/// out: the whole maps are unreadable.
fn differences(described: &Described) -> Vec<String> {
    let catalog = catalog();
    let all: BTreeSet<&String> = catalog.keys().chain(described.keys()).collect();
    all.into_iter()
        .filter(|code| catalog.get(*code) != described.get(*code))
        .map(|code| format!("{code}: documented as {:?}, is {:?}", described.get(code), catalog.get(code)))
        .collect()
}

#[test]
fn reference_lists_every_diagnostic() {
    let page = repo_file("docs/reference/diagnostics.md");
    let mut described = Described::default();
    let mut severity = None;
    for line in page.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            severity = ["Error", "Warning", "Hint"].into_iter().find(|s| heading == format!("{s} severity"));
        }
        if let (Some(severity), Some(row)) = (severity, line.strip_prefix("| "))
            && let Some(code) = row.split(" | ").next().and_then(|cell| codes(cell).next())
        {
            described.insert(code, (severity, line.contains("(off by default)")));
        }
    }
    assert_eq!(differences(&described), Vec::<String>::new());
}

#[test]
fn guide_describes_every_diagnostic() {
    let page = repo_file("docs/guide/diagnostics.md");
    let mut described = Described::default();
    // The strict typing diagnostics share one section, with a row each.
    let mut strict_typing = false;
    for line in page.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            strict_typing = heading.starts_with("Strict typing");
        }
        if strict_typing && let Some(row) = line.strip_prefix("| ") {
            described.extend(codes(row).map(|code| (code, ("Hint", true))));
        }
        if let Some(heading) = line.strip_prefix("### ") {
            let severity = ["Error", "Warning", "Hint"].into_iter().find(|s| heading.contains(&format!("text=\"{s}\"")));
            let off = heading.contains("text=\"Off by default\"");
            described.extend(codes(heading).filter_map(|code| Some((code, (severity?, off)))));
        }
    }
    assert_eq!(differences(&described), Vec::<String>::new());
}

#[test]
fn default_off_lists_are_complete() {
    let off: BTreeSet<String> = DEFAULT_DISABLED_CODES.iter().map(|code| code.to_string()).collect();

    let page = repo_file("docs/guide/configuration.md");
    let list = page.split("#### Diagnostics disabled by default").nth(1).expect("the section")
        .split("\n### ").next().unwrap();
    assert_eq!(codes(list).collect::<BTreeSet<_>>(), off, "docs/guide/configuration.md");

    let schema: serde_json::Value = serde_json::from_str(&repo_file("editors/vscode/wowluarc.schema.json")).unwrap();
    let enable = schema["properties"]["diagnostics"]["properties"]["enable"]["description"].as_str().expect("a description");
    let list = enable.split('(').nth(1).and_then(|rest| rest.split(')').next()).expect("the codes in parentheses");
    assert_eq!(list.split(", ").map(str::to_string).collect::<BTreeSet<_>>(), off, "wowluarc.schema.json");

    let examples: BTreeSet<String> = schema["$defs"]["diagnosticCode"]["examples"].as_array().expect("the codes")
        .iter().map(|code| code.as_str().unwrap().to_string()).collect();
    let all: BTreeSet<String> = CATALOG.iter().map(|def| def.code.to_string()).collect();
    assert_eq!(all.difference(&examples).collect::<Vec<_>>(), Vec::<&String>::new(), "missing from wowluarc.schema.json");
}
