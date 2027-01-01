//! Turns the `UI.xsd` of each wow-ui-source branch into the data the server checks and
//! completes addon XML with (`wowlua_lsp`'s `xml/ui-schema.json`).
//!
//! It reads the part of XML Schema the file uses: extension, substitution groups,
//! attribute groups, types declared in place, enumerations and number ranges. Anything
//! else fails the run, rather than leave a rule out that the server would then report.

use std::collections::BTreeMap;

use crate::xml::schema::{AttributeRule, SchemaData, SchemaFile, TypeData, ValueKind};
use crate::xml::{parse_xml, XmlDocument};

/// Where a wow-ui-source checkout has its schema.
pub(in crate::stub_gen) const UI_SCHEMA_PATH: &str = "Interface/AddOns/Blizzard_SharedXML/UI.xsd";

/// The contents of `ui-schema.json`, for each client's flavors and `UI.xsd` text.
/// Flavors with the same schema share one.
pub(in crate::stub_gen) fn generate_ui_schema(clients: &[(&str, String)]) -> Result<String, String> {
    let mut file = SchemaFile::default();
    for (flavor, xsd) in clients {
        let schema = read_schema(xsd).map_err(|e| format!("{flavor}: {e}"))?;
        match file.schemas.iter_mut().find(|other| SchemaData { flavors: Vec::new(), ..(*other).clone() } == schema) {
            Some(same) => same.flavors.push(flavor.to_string()),
            None => file.schemas.push(SchemaData { flavors: vec![flavor.to_string()], ..schema }),
        }
    }
    let mut json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    json.push('\n');
    Ok(json)
}

/// A name without its namespace prefix.
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

struct Reader<'a> {
    doc: &'a XmlDocument,
    /// The `xs:simpleType`s, `xs:attributeGroup`s and `xs:element`s declared outside
    /// any other, by name.
    simple: BTreeMap<&'a str, usize>,
    attribute_groups: BTreeMap<&'a str, usize>,
    elements: BTreeMap<&'a str, usize>,
    data: SchemaData,
}

fn read_schema(xsd: &str) -> Result<SchemaData, String> {
    let doc = parse_xml(xsd);
    if let Some(error) = doc.errors.first() {
        return Err(format!("UI.xsd isn't well-formed: {}", error.message));
    }
    let root = doc.roots().next().filter(|&r| local(doc.name(r)) == "schema").ok_or("UI.xsd has no schema element")?;
    let declared = |tag: &str| -> BTreeMap<&str, usize> {
        doc.elements[root].children.iter()
            .filter(|&&e| local(doc.name(e)) == tag)
            .filter_map(|&e| Some((doc.value(e, "name")?, e)))
            .collect()
    };
    let mut reader = Reader {
        doc: &doc,
        simple: declared("simpleType"),
        attribute_groups: declared("attributeGroup"),
        elements: declared("element"),
        data: SchemaData::default(),
    };
    for (name, node) in declared("complexType") {
        let kind = reader.complex_type(node, name)?;
        reader.data.types.insert(name.to_string(), kind);
    }
    let elements: Vec<(&str, usize)> = reader.elements.iter().map(|(name, node)| (*name, *node)).collect();
    for &(name, node) in &elements {
        if doc.value(node, "abstract") != Some("true") {
            let kind = reader.type_of_element(node, "")?;
            reader.data.elements.insert(name.to_string(), kind);
        }
    }
    for &(name, _) in &elements {
        let members = reader.members(name);
        if members != [name] {
            reader.data.groups.insert(name.to_string(), members);
        }
    }
    Ok(reader.data)
}

impl Reader<'_> {
    fn children(&self, node: usize) -> Vec<(&str, usize)> {
        self.doc.elements[node].children.iter().map(|&c| (local(self.doc.name(c)), c)).collect()
    }

    /// The elements that can stand where a `head` does, itself included.
    fn members(&self, head: &str) -> Vec<String> {
        let mut members = Vec::new();
        let mut heads = vec![head];
        while let Some(head) = heads.pop() {
            if self.elements.get(head).is_some_and(|&e| self.doc.value(e, "abstract") != Some("true")) {
                members.push(head.to_string());
            }
            heads.extend(self.elements.iter()
                .filter(|(_, e)| self.doc.value(**e, "substitutionGroup").is_some_and(|group| local(group) == head))
                .map(|(name, _)| *name));
        }
        members.sort_unstable();
        members
    }

    /// The name of an element's type, which a type declared in place gets from where
    /// the element is (`@Layers/Layer`).
    fn type_of_element(&mut self, node: usize, inside: &str) -> Result<String, String> {
        let name = self.doc.value(node, "name").ok_or("an element has no name")?;
        if let Some(kind) = self.doc.value(node, "type") {
            return Ok(match local(kind) {
                // `xs:string` and the like: text, without attributes.
                _ if kind.starts_with("xs:") => self.empty_type(),
                simple if self.simple.contains_key(simple) => self.empty_type(),
                complex => complex.to_string(),
            });
        }
        let in_place = self.children(node).into_iter().find(|(tag, _)| *tag == "complexType").map(|(_, c)| c);
        if let Some(in_place) = in_place {
            let path = if inside.is_empty() { format!("@{name}") } else { format!("{inside}/{name}") };
            let kind = self.complex_type(in_place, &path)?;
            self.data.types.insert(path.clone(), kind);
            return Ok(path);
        }
        // Without a type of its own, it has the one of the element it stands for.
        match self.doc.value(node, "substitutionGroup").and_then(|head| self.elements.get(local(head)).copied()) {
            Some(head) => self.type_of_element(head, ""),
            None => Ok(self.empty_type()),
        }
    }

    fn empty_type(&mut self) -> String {
        self.data.types.entry("@empty".to_string()).or_default();
        "@empty".to_string()
    }

    fn complex_type(&mut self, node: usize, path: &str) -> Result<TypeData, String> {
        let mut kind = TypeData::default();
        self.read_content(node, path, &mut kind)?;
        kind.groups.sort_unstable();
        kind.groups.dedup();
        Ok(kind)
    }

    fn read_content(&mut self, node: usize, path: &str, kind: &mut TypeData) -> Result<(), String> {
        let children: Vec<(String, usize)> = self.children(node).into_iter().map(|(tag, c)| (tag.to_string(), c)).collect();
        for (tag, child) in children {
            match tag.as_str() {
                "sequence" | "choice" | "all" | "complexContent" | "simpleContent" => self.read_content(child, path, kind)?,
                "extension" => {
                    let base = self.doc.value(child, "base").ok_or("an extension has no base")?;
                    if !base.starts_with("xs:") {
                        kind.base = Some(local(base).to_string());
                    }
                    self.read_content(child, path, kind)?;
                }
                "element" => match self.doc.value(child, "ref") {
                    Some(head) => {
                        let head = local(head).to_string();
                        if self.members(&head) == [head.as_str()] {
                            let node = self.elements[head.as_str()];
                            let declared = self.type_of_element(node, "")?;
                            kind.children.insert(head, declared);
                        } else {
                            kind.groups.push(head);
                        }
                    }
                    None => {
                        let declared = self.type_of_element(child, path)?;
                        let name = self.doc.value(child, "name").ok_or("an element has no name")?;
                        kind.children.insert(name.to_string(), declared);
                    }
                },
                "attribute" => {
                    let name = self.doc.value(child, "name").ok_or("an attribute has no name")?.to_string();
                    let rule = self.attribute_rule(child)?;
                    kind.attributes.insert(name, rule);
                }
                "attributeGroup" => {
                    let group = self.doc.value(child, "ref").and_then(|group| self.attribute_groups.get(local(group)).copied());
                    self.read_content(group.ok_or("an attribute group isn't declared")?, path, kind)?;
                }
                "annotation" => {}
                other => return Err(format!("UI.xsd has an xs:{other} in {path}, which isn't read")),
            }
        }
        Ok(())
    }

    fn attribute_rule(&mut self, node: usize) -> Result<AttributeRule, String> {
        let mut rule = AttributeRule {
            default: self.doc.value(node, "default").map(str::to_string),
            required: self.doc.value(node, "use") == Some("required"),
            ..AttributeRule::default()
        };
        let in_place = self.children(node).into_iter().find(|(tag, _)| *tag == "simpleType").map(|(_, c)| c);
        match (self.doc.value(node, "type"), in_place) {
            (Some(kind), _) => self.simple_type(kind, &mut rule)?,
            (None, Some(simple)) => self.restriction(simple, None, &mut rule)?,
            (None, None) => {}
        }
        Ok(rule)
    }

    fn simple_type(&mut self, name: &str, rule: &mut AttributeRule) -> Result<(), String> {
        rule.kind = match name {
            "xs:string" | "xs:NMTOKEN" => ValueKind::Text,
            "xs:boolean" => ValueKind::Boolean,
            "xs:int" | "xs:integer" => ValueKind::Integer,
            "xs:unsignedInt" => {
                rule.min = Some(0.0);
                ValueKind::Integer
            }
            "xs:float" | "xs:double" | "xs:decimal" => ValueKind::Number,
            _ => {
                let name = local(name);
                let node = *self.simple.get(name).ok_or_else(|| format!("UI.xsd doesn't declare the type {name}"))?;
                return self.restriction(node, Some(name), rule);
            }
        };
        Ok(())
    }

    /// The rule a simple type's restriction sets, an enumeration being kept under `name`.
    fn restriction(&mut self, node: usize, name: Option<&str>, rule: &mut AttributeRule) -> Result<(), String> {
        let restriction = self.children(node).into_iter().find(|(tag, _)| *tag == "restriction").map(|(_, c)| c)
            .ok_or("a simple type isn't a restriction")?;
        let facets: Vec<(String, String)> = self.children(restriction).into_iter()
            .filter_map(|(facet, c)| Some((facet.to_string(), self.doc.value(c, "value")?.to_string())))
            .collect();
        let values: Vec<String> = facets.iter().filter(|(facet, _)| facet == "enumeration").map(|(_, value)| value.clone()).collect();
        if !values.is_empty() {
            let name = name.map_or_else(|| values.join("|"), str::to_string);
            self.data.enums.insert(name.clone(), values);
            rule.kind = ValueKind::Enum(name);
            return Ok(());
        }
        let base = self.doc.value(restriction, "base").ok_or("a restriction has no base")?.to_string();
        self.simple_type(&base, rule)?;
        for (facet, value) in &facets {
            let number = || value.parse::<f64>().map_err(|e| format!("{facet} {value}: {e}"));
            match facet.as_str() {
                "minInclusive" => rule.min = Some(number()?),
                "maxInclusive" => rule.max = Some(number()?),
                other => return Err(format!("UI.xsd has an xs:{other}, which isn't read")),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::schema::{ElementType, Schema};

    const XSD: &str = r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema">
        <xs:simpleType name="POINT"><xs:restriction base="xs:NMTOKEN"><xs:enumeration value="TOP"/><xs:enumeration value="LEFT"/></xs:restriction></xs:simpleType>
        <xs:simpleType name="Share"><xs:restriction base="xs:float"><xs:minInclusive value="0"/><xs:maxInclusive value="1"/></xs:restriction></xs:simpleType>
        <xs:attributeGroup name="Shared"><xs:attribute name="alpha" type="Share" default="1.0"/></xs:attributeGroup>
        <xs:complexType name="Base"><xs:attribute name="name" type="xs:string" use="required"/></xs:complexType>
        <xs:complexType name="BoxType"><xs:complexContent><xs:extension base="ui:Base">
            <xs:choice><xs:element ref="Part"/><xs:element ref="Alone"/></xs:choice>
            <xs:attributeGroup ref="Shared"/>
            <xs:attribute name="level"><xs:simpleType><xs:restriction base="xs:int"><xs:maxInclusive value="7"/></xs:restriction></xs:simpleType></xs:attribute>
        </xs:extension></xs:complexContent></xs:complexType>
        <xs:element name="Part" abstract="true"/>
        <xs:element name="Spot" substitutionGroup="ui:Part"><xs:complexType><xs:sequence>
            <xs:element name="Pin"><xs:complexType><xs:attribute name="point" type="ui:POINT"/></xs:complexType></xs:element>
        </xs:sequence></xs:complexType></xs:element>
        <xs:element name="Alone" type="Base"/>
        <xs:element name="Box" type="BoxType"/>
    </xs:schema>"#;

    #[test]
    fn reads_what_ui_xsd_uses() {
        let schema = Schema::new(read_schema(XSD).unwrap());
        let of = |name: &str| schema.element_type(name).unwrap();
        let of_root = |name: &str| of(schema.root(name).unwrap());
        let child = |parent: &str, name: &str| of_root(parent).child(name).map(|(_, kind)| kind.to_string());
        assert_eq!(schema.root("Part"), None, "abstract");
        assert_eq!(child("Box", "Spot").as_deref(), Some("@Spot"));
        assert_eq!(child("Box", "Alone").as_deref(), Some("Base"));
        assert_eq!(child("Spot", "Pin").as_deref(), Some("@Spot/Pin"));
        let rule = |kind: &ElementType, name: &str| kind.attribute(name).unwrap().1.clone();
        let box_type = of_root("Box");
        assert!(rule(box_type, "name").required, "inherited");
        assert_eq!(rule(box_type, "alpha"), AttributeRule {
            kind: ValueKind::Number, default: Some("1.0".to_string()), min: Some(0.0), max: Some(1.0), ..AttributeRule::default()
        });
        assert_eq!(rule(box_type, "level"), AttributeRule { kind: ValueKind::Integer, max: Some(7.0), ..AttributeRule::default() });
        let point = rule(of("@Spot/Pin"), "point");
        assert_eq!(schema.values(&point.kind).unwrap(), ["TOP", "LEFT"]);
    }

    #[test]
    fn clients_with_one_schema_share_it() {
        let other = XSD.replace("\"Pin\"", "\"Needle\"");
        let json = generate_ui_schema(&[("retail", XSD.to_string()), ("classic", other), ("forever", XSD.to_string())]).unwrap();
        let file: SchemaFile = serde_json::from_str(&json).unwrap();
        let flavors: Vec<Vec<String>> = file.schemas.into_iter().map(|s| s.flavors).collect();
        assert_eq!(flavors, [vec!["retail", "forever"], vec!["classic"]]);
    }

    #[test]
    fn what_it_cannot_read_fails() {
        assert!(read_schema(&XSD.replace("xs:maxInclusive value=\"7\"", "xs:totalDigits value=\"7\"")).is_err());
        assert!(read_schema("<xs:schema><xs:element>").is_err());
    }
}
