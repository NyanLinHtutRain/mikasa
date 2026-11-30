#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

/// Structural containers that survive sanitizing only to keep their block boundary; they become `div`.
pub const DIV_LIKE: &[&str] = &[
    "section",
    "article",
    "header",
    "footer",
    "main",
    "nav",
    "aside",
    "figure",
    "figcaption",
    "details",
    "summary",
    "address",
    "center",
    "dl",
    "dt",
    "dd",
];

const BLOCKS: &[&str] = &[
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "blockquote",
    "pre",
    "table",
    "caption",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "hr",
];

pub fn is_block(name: &str) -> bool {
    BLOCKS.contains(&name)
}

impl Node {
    pub fn element(name: &str, children: Vec<Node>) -> Self {
        Self::Element(Element {
            name: name.to_owned(),
            attrs: Vec::new(),
            children,
        })
    }

    pub fn is_block(&self) -> bool {
        matches!(self, Self::Element(element) if is_block(&element.name))
    }

    pub fn is_named(&self, name: &str) -> bool {
        matches!(self, Self::Element(element) if element.name == name)
    }

    /// True when the node shows something: non-blank text, an image or a rule.
    pub fn has_content(&self) -> bool {
        match self {
            Self::Text(text) => !text.trim().is_empty(),
            Self::Element(element) => element.has_content(),
        }
    }
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn has_content(&self) -> bool {
        matches!(self.name.as_str(), "img" | "hr") || self.children.iter().any(Node::has_content)
    }
}

/// The first text node that holds visible text, unless an image, rule or code span comes before it.
pub fn leading_text(nodes: &mut [Node]) -> Option<&mut String> {
    for node in nodes {
        match node {
            Node::Text(text) if text.trim().is_empty() => {}
            Node::Text(text) => return Some(text),
            Node::Element(element) if matches!(element.name.as_str(), "img" | "hr" | "code") => {
                return None;
            }
            Node::Element(element) if element.has_content() => {
                return leading_text(&mut element.children);
            }
            Node::Element(_) => {}
        }
    }
    None
}
