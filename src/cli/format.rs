//! `format` subcommand: format Lua and UI XML files in place, as the language server
//! does in an editor.

use std::path::{Path, PathBuf};

use wowlua_ls::config::ProjectConfigs;
use wowlua_ls::lsp::formatting::{format_text, FormatOptions};
use wowlua_ls::xml;

use super::CliResult;

#[derive(Clone, Copy)]
pub(crate) enum Indent {
    Tabs,
    Spaces(usize),
}

pub(crate) fn parse_indent(written: &str) -> Result<Indent, String> {
    match written {
        "tabs" | "tab" => Ok(Indent::Tabs),
        _ => written.parse().ok().filter(|n| (1..=16).contains(n)).map(Indent::Spaces)
            .ok_or_else(|| "expected `tabs` or a number of spaces from 1 to 16".to_string()),
    }
}

/// What formatting a file came to.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Changed(String),
    Unchanged,
    /// Left alone, and why.
    Failed(&'static str),
    /// XML that isn't a WoW addon's.
    NotOurs,
}

/// Whether the command formats this kind of file.
fn is_formattable(path: &Path) -> bool {
    is(path, "lua") || is(path, "xml")
}

fn format_file(path: &Path, text: &str, indent: Option<Indent>) -> Outcome {
    // A byte order mark isn't the formatters' business.
    let (mark, body) = text.strip_prefix('\u{feff}').map_or(("", text), |body| ("\u{feff}", body));
    let options = |own: FormatOptions| match indent {
        None => own,
        Some(Indent::Tabs) => FormatOptions { tab_size: 4, insert_spaces: false, insert_final_newline: true },
        Some(Indent::Spaces(tab_size)) => FormatOptions { tab_size, insert_spaces: true, insert_final_newline: true },
    };
    let formatted = if is(path, "xml") {
        let doc = xml::parse_xml(body);
        if doc.kind().is_none() {
            return Outcome::NotOurs;
        }
        xml::format_xml(body, options(xml::format::indentation(&doc)))
    } else if wowlua_ls::has_shebang(body) {
        return Outcome::Unchanged;
    } else {
        format_text(body, options(FormatOptions::of_lua(body)))
    };
    match formatted {
        None => Outcome::Failed("it has syntax errors"),
        Some(formatted) if formatted == body => Outcome::Unchanged,
        Some(formatted) => Outcome::Changed(format!("{mark}{formatted}")),
    }
}

fn is(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

/// The Lua and XML files under `dir` that are the project's own: not ignored, not a
/// library's, and not behind a link, which may lead out of it.
fn collect(dir: &Path, configs: &mut ProjectConfigs, files: &mut Vec<PathBuf>) {
    configs.try_load(dir);
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let path = entry.path();
        if wowlua_ls::lsp::dir_walk::is_link(&entry) || configs.is_ignored(&path) || configs.is_library(&path) {
            continue;
        }
        if path.is_dir() {
            wowlua_ls::syntax::stack::ensure_sufficient_stack(|| collect(&path, configs, files));
        } else if is_formattable(&path) && configs.format_enable_for(&path) {
            files.push(path);
        }
    }
}

pub fn run(paths: Vec<PathBuf>, check: bool, indent: Option<Indent>) -> CliResult {
    // All files are found before the first is written: without its config, which of a
    // folder's are a library's isn't known.
    let mut roots: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    let mut broken: Vec<String> = Vec::new();
    for root in paths {
        let mut files = Vec::new();
        if root.is_dir() {
            let mut configs = ProjectConfigs::default();
            for above in root.ancestors().skip(1).collect::<Vec<_>>().into_iter().rev() {
                configs.try_load(above);
            }
            collect(&root, &mut configs, &mut files);
            broken.extend(configs.reports().iter().filter_map(|report| {
                Some(format!("{}: {}", report.path.display(), report.failure.as_ref()?.problem.message))
            }));
            broken.extend(configs.unreadable_files().iter().map(|file| format!("{}: it can't be read", file.path.display())));
        } else if is_formattable(&root) {
            files.push(root.clone());
        } else {
            eprintln!("{}: skipped: not a .lua or .xml file", root.display());
        }
        roots.push((root, files));
    }
    if !broken.is_empty() {
        broken.sort();
        broken.dedup();
        for problem in broken {
            eprintln!("{problem}");
        }
        eprintln!("Nothing formatted: fix the config first. It says which files are a library's or ignored.");
        std::process::exit(1);
    }
    let (mut changed, mut unchanged, mut failed) = (0usize, 0usize, 0usize);
    for (root, files) in roots {
        let base = if root.is_dir() { root.as_path() } else { root.parent().unwrap_or(&root) };
        for file in files {
            let name = file.strip_prefix(base).unwrap_or(&file).display();
            // Text that isn't UTF-8 would be written back changed.
            let outcome = match std::fs::read(&file).map(String::from_utf8) {
                Ok(Ok(text)) => format_file(&file, &text, indent),
                Ok(Err(_)) => Outcome::Failed("it isn't UTF-8 text"),
                Err(_) => Outcome::Failed("it can't be read"),
            };
            match outcome {
                Outcome::Changed(text) => {
                    if !check && let Err(e) = std::fs::write(&file, text) {
                        eprintln!("{name}: not formatted: {e}");
                        failed += 1;
                        continue;
                    }
                    println!("{name}");
                    changed += 1;
                }
                Outcome::Unchanged => unchanged += 1,
                Outcome::Failed(reason) => {
                    eprintln!("{name}: not formatted: {reason}");
                    failed += 1;
                }
                Outcome::NotOurs => {}
            }
        }
    }
    let files = |n: usize| format!("{n} {}", if n == 1 { "file" } else { "files" });
    let verb = if check { "would be formatted" } else { "formatted" };
    eprintln!("{} {verb}, {} already were{}", files(changed), unchanged, if failed > 0 { format!(", {failed} couldn't be") } else { String::new() });
    if failed > 0 || (check && changed > 0) {
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_by_extension() {
        let of = |path: &str, text: &str| format_file(Path::new(path), text, None);
        assert_eq!(of("a.xml", "<Ui>\n<Frame  name=\"A\"/>\n</Ui>\n"), Outcome::Changed("<Ui>\n    <Frame name=\"A\"/>\n</Ui>\n".to_string()));
        assert_eq!(of("a.lua", "\u{feff}if a then\nb( 1)\nend\n"), Outcome::Changed("\u{feff}if a then\n    b(1)\nend\n".to_string()));
        assert_eq!(of("a.lua", "local a = 1\n"), Outcome::Unchanged);
        assert_eq!(of("a.XML", "<Ui>\n<Frame>\n</Ui>\n"), Outcome::Failed("it has syntax errors"));
        assert_eq!(of("pom.xml", "<project>\n<a/>\n</project>\n"), Outcome::NotOurs);
    }

    #[test]
    fn indentation_argument() {
        assert!(matches!(parse_indent("tabs"), Ok(Indent::Tabs)));
        assert!(matches!(parse_indent("2"), Ok(Indent::Spaces(2))));
        assert!(parse_indent("0").is_err() && parse_indent("wide").is_err());
    }
}
