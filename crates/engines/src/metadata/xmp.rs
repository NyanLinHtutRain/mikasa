//! Reads the properties of an XMP packet and replaces the ones an edit sets.
use crate::libreoffice::escape;
use roxmltree::{Document, Node};
use std::ops::Range;

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const PDF: &str = "http://ns.adobe.com/pdf/1.3/";

/// An XMP property an edit can set, and how its value is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Property {
    Title,
    Creator,
    Description,
    Subject,
    Keywords,
}

impl Property {
    fn name(self) -> (&'static str, &'static str) {
        match self {
            Property::Title => (DC, "title"),
            Property::Creator => (DC, "creator"),
            Property::Description => (DC, "description"),
            Property::Subject => (DC, "subject"),
            Property::Keywords => (PDF, "Keywords"),
        }
    }

    fn element(self, value: &str) -> String {
        let (namespace, name) = self.name();
        let prefix = if namespace == DC { "dc" } else { "pdf" };
        let item = |text: &str| format!("<rdf:li>{}</rdf:li>", escape(text));
        let body = match self {
            Property::Title | Property::Description => format!(
                "<rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt>",
                escape(value)
            ),
            Property::Creator => format!("<rdf:Seq>{}</rdf:Seq>", item(value)),
            Property::Subject => {
                let words = value.split([',', ';']).map(str::trim);
                let items: String = words.filter(|word| !word.is_empty()).map(item).collect();
                format!("<rdf:Bag>{items}</rdf:Bag>")
            }
            Property::Keywords => escape(value),
        };
        format!("<{prefix}:{name}>{body}</{prefix}:{name}>")
    }
}

/// The packet's simple, list and alternative-language properties as `(prefix:name, value)` pairs.
pub fn properties(xmp: &str) -> Vec<(String, String)> {
    let Ok(document) = Document::parse(xmp) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for description in descriptions(&document) {
        let attributes = description
            .attributes()
            .filter(|attribute| attribute.namespace().is_some_and(|ns| ns != RDF));
        for attribute in attributes {
            let name = xmp[attribute.range_qname()].to_string();
            found.push((name, attribute.value().trim().to_string()));
        }
        let elements = description.children().filter(Node::is_element);
        found.extend(elements.filter_map(|property| Some((qname(property), value(property)?))));
    }
    found.retain(|(_, value)| !value.is_empty());
    found
}

/// `xmp` with each property in `edits` replaced by its new value, or `None` when the packet does not parse.
pub fn edit(xmp: &str, edits: &[(Property, String)]) -> Option<String> {
    let document = Document::parse(xmp).ok()?;
    let rdf = document
        .descendants()
        .find(|n| n.has_tag_name((RDF, "RDF")))?;
    let rdf_end = rdf.range().end;
    let insert_at = xmp[..rdf_end].rfind("</")?;
    let edited = |namespace: Option<&str>, name: &str| {
        edits
            .iter()
            .any(|(property, _)| property.name() == (namespace.unwrap_or_default(), name))
    };
    let mut removed: Vec<Range<usize>> = Vec::new();
    let mut about = String::new();
    for description in descriptions(&document) {
        about = description
            .attribute((RDF, "about"))
            .unwrap_or_default()
            .into();
        let attributes = description.attributes();
        removed.extend(
            attributes
                .filter(|a| edited(a.namespace(), a.name()))
                .map(|a| a.range()),
        );
        let elements = description.children().filter(Node::is_element);
        removed.extend(
            elements
                .filter(|e| edited(e.tag_name().namespace(), e.tag_name().name()))
                .map(|e| e.range()),
        );
    }
    removed.sort_by_key(|range| range.start);
    let mut out = String::with_capacity(xmp.len());
    let mut at = 0;
    for range in removed {
        out.push_str(&xmp[at..range.start]);
        at = range.end;
    }
    out.push_str(&xmp[at..insert_at]);
    out.push_str(&format!(
        "<rdf:Description xmlns:rdf=\"{RDF}\" xmlns:dc=\"{DC}\" xmlns:pdf=\"{PDF}\" rdf:about=\"{}\">",
        escape(&about)
    ));
    for (property, value) in edits {
        out.push_str(&property.element(value));
    }
    out.push_str("</rdf:Description>");
    out.push_str(&xmp[insert_at..]);
    Some(out)
}

/// The top-level descriptions; nested ones belong to structured properties.
fn descriptions<'a>(document: &'a Document) -> impl Iterator<Item = Node<'a, 'a>> {
    document.descendants().filter(|node| {
        node.has_tag_name((RDF, "Description"))
            && node
                .parent()
                .is_some_and(|parent| parent.has_tag_name((RDF, "RDF")))
    })
}

fn qname(node: Node) -> String {
    let name = node.tag_name();
    let prefix = name.namespace().and_then(|ns| node.lookup_prefix(ns));
    match prefix {
        Some(prefix) if !prefix.is_empty() => format!("{prefix}:{}", name.name()),
        _ => name.name().into(),
    }
}

/// Plain text, or the items of an `rdf:Alt`, `rdf:Seq` or `rdf:Bag` joined with commas; `None` for structures.
fn value(property: Node) -> Option<String> {
    let list = property.children().find(|node| {
        ["Alt", "Seq", "Bag"]
            .iter()
            .any(|kind| node.has_tag_name((RDF, *kind)))
    });
    match list {
        Some(list) => {
            let items = list
                .children()
                .filter(|node| node.has_tag_name((RDF, "li")));
            let texts: Vec<&str> = items
                .filter_map(|item| item.text())
                .map(str::trim)
                .collect();
            Some(texts.join(", "))
        }
        None if property.children().all(|node| node.is_text()) => {
            Some(property.text().unwrap_or_default().trim().into())
        }
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKET: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:CreatorTool="Writer" pdf:Keywords="old">
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">Old title</rdf:li></rdf:Alt></dc:title>
<dc:creator><rdf:Seq><rdf:li>Ada</rdf:li><rdf:li>Bo</rdf:li></rdf:Seq></dc:creator>
<xmp:CreateDate>2024-05-31T14:30:00+02:00</xmp:CreateDate>
<xmp:Thumbnails><rdf:Alt><rdf:li rdf:parseType="Resource"><xmp:image>abc</xmp:image></rdf:li></rdf:Alt></xmp:Thumbnails>
</rdf:Description></rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>"#;

    #[test]
    fn properties_read_attributes_text_and_lists() {
        let found = properties(PACKET);
        let get = |name: &str| {
            let pair = found.iter().find(|(key, _)| key == name);
            pair.map(|(_, value)| value.as_str())
        };
        assert_eq!(get("xmp:CreatorTool"), Some("Writer"));
        assert_eq!(get("pdf:Keywords"), Some("old"));
        assert_eq!(get("dc:title"), Some("Old title"));
        assert_eq!(get("dc:creator"), Some("Ada, Bo"));
        assert_eq!(get("xmp:CreateDate"), Some("2024-05-31T14:30:00+02:00"));
        assert_eq!(get("xmp:Thumbnails"), None);
        assert!(properties("not xml").is_empty());
    }

    #[test]
    fn edit_replaces_the_set_properties_and_keeps_the_rest() {
        let edits = [
            (Property::Title, "New <title>".to_string()),
            (Property::Keywords, "a, b".to_string()),
            (Property::Subject, "a, b".to_string()),
        ];
        let edited = edit(PACKET, &edits).unwrap();
        let found = properties(&edited);
        let all = |name: &str| -> Vec<&str> {
            let pairs = found.iter().filter(|(key, _)| key == name);
            pairs.map(|(_, value)| value.as_str()).collect()
        };
        assert_eq!(all("dc:title"), ["New <title>"]);
        assert_eq!(all("pdf:Keywords"), ["a, b"]);
        assert_eq!(all("dc:subject"), ["a, b"]);
        assert_eq!(all("dc:creator"), ["Ada, Bo"]);
        assert_eq!(all("xmp:CreatorTool"), ["Writer"]);
        assert!(edited.starts_with("<?xpacket begin"));
        assert!(edited.ends_with("<?xpacket end=\"w\"?>"));
        assert_eq!(edit("<x/>", &edits), None);
    }
}
