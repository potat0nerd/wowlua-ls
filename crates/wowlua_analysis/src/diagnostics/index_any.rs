use crate::analysis::{AccessKind, AnalysisResult};
use crate::syntax::tree::SyntaxTree;
use super::secret_values::{holds_unproven, one_report_per_value, operand_name, untyped_reason, Proof, SecretReport, UntypedReasons};
use super::{DiagnosticPass, WowDiagnostic};

/// `index-any`: indexing a value nothing says is a table. A number, boolean,
/// function or nil errors there (a string reads `string`'s functions).
///
/// Only a check of what the value is clears it: a truth test rules out nil alone,
/// and `canaccessvalue` says only that it isn't secret. Of a chain `a.b.c`, the
/// first unproven value is the one reported.
pub struct IndexAny;

impl DiagnosticPass for IndexAny {
    fn run(&self, analysis: &AnalysisResult, tree: &SyntaxTree, diags: &mut Vec<WowDiagnostic>) {
        // `local a, b = f()` lowers the call once per name; report each site once.
        let mut seen = crate::collections::HashSet::default();
        let mut reports = Vec::new();
        let reasons = UntypedReasons::default();
        for site in &analysis.ir.access_sites {
            // A string has methods, too.
            let (needed, action) = match site.kind {
                AccessKind::Index => ("a table", "indexing"),
                AccessKind::Method => ("a table or string", "calling a method on"),
                AccessKind::Call => continue,
            };
            let range = (site.start, site.end);
            if !holds_unproven(analysis, site.receiver, Proof::Type, &reasons) || !seen.insert(range) {
                continue;
            }
            let name = operand_name(analysis, site.receiver).map(|(_, name)| name);
            let subject = name.as_ref().map_or_else(|| "this value".to_string(), |name| format!("`{name}`"));
            let check = match name {
                Some(name) if matches!(site.kind, AccessKind::Index) => format!("`type({name}) == \"table\"`"),
                Some(name) => format!("`type({name})`"),
                None => "its `type()`".to_string(),
            };
            let why = untyped_reason(analysis, site.receiver, &reasons).unwrap_or("is typed `any`");
            reports.push(SecretReport {
                def: &super::INDEX_ANY,
                range,
                message: format!("{subject} {why} and may not be {needed}; {action} it errors then; check {check} or give it a type"),
                culprit: site.receiver,
            });
        }
        for report in one_report_per_value(analysis, tree, reports) {
            report.def.emit(diags, report.message, report.range.0 as usize, report.range.1 as usize);
        }
    }
}
