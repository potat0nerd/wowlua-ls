//! Editing support for WoW UI `.xml` files: parsing ([`parse`]), the rules the
//! client's schema sets ([`schema`]), diagnostics, formatting, and what the cursor is
//! on. See `.claude/XML.md`.

pub mod completion;
pub mod diagnostics;
pub mod docs;
pub mod format;
pub mod parse;
pub mod schema;
pub mod suppress;
pub mod target;

pub use diagnostics::{run_diagnostics, XmlDiagnostic};
pub use format::format_xml;
pub use parse::{parse_xml, DocumentKind, Span, XmlDocument};
pub use target::Workspace;
