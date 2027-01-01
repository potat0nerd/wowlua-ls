//! Which elements, attributes and values the client's XML takes, from the schema
//! Blizzard ships with its interface code (`UI.xsd`).
//!
//! `ui-schema.json` holds it as data, one schema per set of flavors whose clients share
//! one. `regenerate-stubs` writes it (`wowlua_stub_gen`'s `ui_schema.rs`): don't edit it.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SchemaFile {
    pub schemas: Vec<SchemaData>,
}

/// One client's schema, as written in the file: maps are ordered, so regenerating it
/// changes only what changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SchemaData {
    /// The flavors whose client has it, by their config names.
    pub flavors: Vec<String>,
    /// The elements that can stand for another, by its name: any `<Frame>`, `<Button>`…
    /// goes where a `FrameRef` does.
    pub groups: BTreeMap<String, Vec<String>>,
    /// The elements declared outside any other, with their type.
    pub elements: BTreeMap<String, String>,
    /// The values of each enumeration.
    pub enums: BTreeMap<String, Vec<String>>,
    pub types: BTreeMap<String, TypeData>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TypeData {
    /// The type this one adds to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Child elements, with their type.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub children: BTreeMap<String, String>,
    /// The groups whose elements are children too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, AttributeRule>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AttributeRule {
    #[serde(rename = "type")]
    pub kind: ValueKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueKind {
    #[default]
    Text,
    Boolean,
    Integer,
    Number,
    /// One of the values of this enumeration.
    Enum(String),
}

/// An element type with what it inherits.
#[derive(Debug, Default)]
pub struct ElementType {
    /// Child elements by lowercase name: their name, and their type's.
    children: BTreeMap<String, (String, String)>,
    /// Attributes by lowercase name.
    attributes: BTreeMap<String, (String, AttributeRule)>,
}

impl ElementType {
    /// The child element `name` (in any case, as the client reads names) and its type.
    pub fn child(&self, name: &str) -> Option<(&str, &str)> {
        self.children.get(&name.to_ascii_lowercase()).map(|(name, kind)| (name.as_str(), kind.as_str()))
    }

    pub fn children(&self) -> impl Iterator<Item = &str> {
        self.children.values().map(|(name, _)| name.as_str())
    }

    pub fn attribute(&self, name: &str) -> Option<(&str, &AttributeRule)> {
        self.attributes.get(&name.to_ascii_lowercase()).map(|(name, rule)| (name.as_str(), rule))
    }

    pub fn attributes(&self) -> impl Iterator<Item = (&str, &AttributeRule)> {
        self.attributes.values().map(|(name, rule)| (name.as_str(), rule))
    }
}

/// A client's schema, ready to look things up in.
#[derive(Debug)]
pub struct Schema {
    flavors: u8,
    elements: HashMap<String, (String, String)>,
    enums: BTreeMap<String, Vec<String>>,
    types: HashMap<String, ElementType>,
}

impl Schema {
    pub fn new(data: SchemaData) -> Schema {
        let mut types: HashMap<String, ElementType> = HashMap::default();
        for name in data.types.keys() {
            let mut resolved = ElementType::default();
            // Its own declarations come after, and replace, the ones it inherits.
            let mut chain = Vec::new();
            let mut next = Some(name);
            while let Some(kind) = next.and_then(|name| data.types.get(name)) {
                if chain.len() > data.types.len() {
                    break;
                }
                chain.push(kind);
                next = kind.base.as_ref();
            }
            for kind in chain.into_iter().rev() {
                let of_group = |group: &String| data.groups.get(group).into_iter().flatten()
                    .filter_map(|name| Some((name, data.elements.get(name)?)));
                let children = kind.groups.iter().flat_map(of_group).chain(&kind.children);
                resolved.children.extend(children.map(|(name, kind)| (name.to_ascii_lowercase(), (name.clone(), kind.clone()))));
                resolved.attributes.extend(kind.attributes.iter().map(|(name, rule)| (name.to_ascii_lowercase(), (name.clone(), rule.clone()))));
            }
            types.insert(name.clone(), resolved);
        }
        Schema {
            flavors: crate::flavor::parse_flavor_list(&data.flavors),
            elements: data.elements.into_iter().map(|(name, kind)| (name.to_ascii_lowercase(), (name, kind))).collect(),
            enums: data.enums,
            types,
        }
    }

    /// The type of `name` as a document's root.
    pub fn root(&self, name: &str) -> Option<&str> {
        self.elements.get(&name.to_ascii_lowercase()).map(|(_, kind)| kind.as_str())
    }

    /// Whether an element of this name exists, wherever it goes.
    pub fn has_element(&self, name: &str) -> bool {
        self.elements.contains_key(&name.to_ascii_lowercase()) || self.types.values().any(|kind| kind.child(name).is_some())
    }

    pub fn types(&self) -> impl Iterator<Item = &ElementType> {
        self.types.values()
    }

    pub fn element_type(&self, name: &str) -> Option<&ElementType> {
        self.types.get(name)
    }

    /// The values an attribute takes, if it takes only some.
    pub fn values(&self, kind: &ValueKind) -> Option<&[String]> {
        match kind {
            ValueKind::Enum(name) => self.enums.get(name).map(Vec::as_slice),
            _ => None,
        }
    }

    /// The names of the elements a `child` goes in, as written in the schema.
    pub fn parents_of(&self, child: &str) -> Vec<&str> {
        let mut parents: Vec<&str> = self.elements.values()
            .map(|(name, kind)| (name.as_str(), kind))
            .chain(self.types.values().flat_map(|kind| kind.children.values().map(|(name, kind)| (name.as_str(), kind))))
            .filter(|(_, kind)| self.types.get(*kind).is_some_and(|kind| kind.child(child).is_some()))
            .map(|(name, _)| name)
            .collect();
        parents.sort_unstable();
        parents.dedup();
        parents
    }
}

static SCHEMAS: LazyLock<Vec<Schema>> = LazyLock::new(|| {
    match serde_json::from_str::<SchemaFile>(include_str!("ui-schema.json")) {
        Ok(file) => file.schemas.into_iter().map(Schema::new).collect(),
        Err(e) => {
            log::error!("the built-in UI schema can't be read: {e}");
            Vec::new()
        }
    }
});

/// The schemas of the clients a file loads in, `flavors` being its addon's mask: all of
/// them when nothing says which those are.
pub fn schemas_for(flavors: u8) -> Vec<&'static Schema> {
    let of_flavors: Vec<&Schema> = SCHEMAS.iter().filter(|schema| schema.flavors & flavors != 0).collect();
    if of_flavors.is_empty() { SCHEMAS.iter().collect() } else { of_flavors }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flavor::{FLAVOR_CLASSIC, FLAVOR_PTR, FLAVOR_RETAIL};

    fn only(flavor: u8) -> &'static Schema {
        let schemas = schemas_for(flavor);
        assert_eq!(schemas.len(), 1);
        schemas[0]
    }

    /// The type of the element at `path`, from the root.
    fn at<'a>(schema: &'a Schema, path: &[&str]) -> &'a ElementType {
        let mut kind = schema.element_type(schema.root(path[0]).unwrap()).unwrap();
        for name in &path[1..] {
            kind = schema.element_type(kind.child(name).unwrap_or_else(|| panic!("{name} in {path:?}")).1).unwrap();
        }
        kind
    }

    #[test]
    fn every_flavor_has_a_schema() {
        for flavor in [1, 2, 4, 8, 16] {
            assert_eq!(schemas_for(flavor).len(), 1, "{flavor}");
        }
        assert_eq!(schemas_for(0).len(), SCHEMAS.len());
        assert!(SCHEMAS.len() >= 2);
    }

    #[test]
    fn elements_take_what_they_inherit() {
        let schema = only(FLAVOR_RETAIL);
        // `Button` adds to `Frame`, which adds to a layout frame.
        let button = at(schema, &["Ui", "Button"]);
        for attribute in ["registerForClicks", "frameStrata", "parentKey", "INHERITS"] {
            assert!(button.attribute(attribute).is_some(), "{attribute}");
        }
        assert!(button.attribute("drawLayer").is_none());
        for child in ["NormalTexture", "Layers", "Size", "scripts"] {
            assert!(button.child(child).is_some(), "{child}");
        }
        assert!(at(schema, &["Ui", "Frame"]).child("NormalTexture").is_none());
        assert!(at(schema, &["Ui", "Frame", "Layers", "Layer"]).child("FontString").is_some());
    }

    #[test]
    fn values_and_places() {
        let schema = only(FLAVOR_RETAIL);
        let (name, rule) = at(schema, &["Ui", "Frame", "Anchors", "Anchor"]).attribute("POINT").unwrap();
        assert_eq!(name, "point");
        assert!(schema.values(&rule.kind).unwrap().contains(&"TOPLEFT".to_string()));
        assert_eq!(schema.parents_of("Anchor"), ["Anchors"]);
        assert!(schema.has_element("anchor") && !schema.has_element("Anker"));
    }

    #[test]
    fn clients_differ() {
        assert!(!only(FLAVOR_CLASSIC).has_element("RadialProgress"));
        assert!(only(FLAVOR_RETAIL).has_element("RadialProgress"));
        assert_eq!(schemas_for(FLAVOR_RETAIL | FLAVOR_PTR | FLAVOR_CLASSIC).len(), 3);
    }
}
