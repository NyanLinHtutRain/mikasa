use crate::dom::{Node, is_block};

/// Collapses whitespace like a browser does, outside `pre`, and trims it at block edges and breaks.
pub fn collapse(mut nodes: Vec<Node>) -> Vec<Node> {
    block(&mut nodes);
    nodes
}

fn block(nodes: &mut Vec<Node>) {
    let mut space = true;
    inline(nodes, &mut space);
    trim_end(nodes);
}

fn inline(nodes: &mut Vec<Node>, space: &mut bool) {
    for index in 0..nodes.len() {
        let (before, rest) = nodes.split_at_mut(index);
        match &mut rest[0] {
            Node::Text(text) => *text = squeeze(text, space),
            Node::Element(element) if element.name == "pre" => {
                trim_end(before);
                *space = true;
            }
            Node::Element(element) if is_block(&element.name) => {
                trim_end(before);
                block(&mut element.children);
                *space = true;
            }
            Node::Element(element) if element.name == "br" => {
                trim_end(before);
                *space = true;
            }
            Node::Element(element) if element.name == "img" => *space = false,
            Node::Element(element) => inline(&mut element.children, space),
        }
    }
    nodes.retain(|node| !matches!(node, Node::Text(text) if text.is_empty()));
}

fn squeeze(text: &str, space: &mut bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_whitespace() {
            if !*space {
                out.push(' ');
            }
            *space = true;
        } else {
            out.push(c);
            *space = false;
        }
    }
    out
}

/// Returns true when trimming should continue into earlier siblings.
fn trim_end(nodes: &mut [Node]) -> bool {
    for node in nodes.iter_mut().rev() {
        match node {
            Node::Text(text) => {
                text.truncate(text.trim_end_matches(' ').len());
                if !text.is_empty() {
                    return false;
                }
            }
            Node::Element(element) if is_block(&element.name) => return false,
            Node::Element(element) if matches!(element.name.as_str(), "br" | "img") => {
                return false;
            }
            Node::Element(element) => {
                let done = !trim_end(&mut element.children);
                element
                    .children
                    .retain(|child| !matches!(child, Node::Text(text) if text.is_empty()));
                if done {
                    return false;
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn collapsed(html: &str) -> Vec<Node> {
        collapse(parse::html(html))
    }

    #[test]
    fn collapses_runs_and_line_breaks_into_one_space() {
        assert_eq!(
            collapsed("<p>  a   b\n\tc  </p>"),
            parse::html("<p>a b c</p>")
        );
    }

    #[test]
    fn collapses_across_inline_tags() {
        assert_eq!(
            collapsed("<p>a <strong> b </strong> c</p>"),
            parse::html("<p>a <strong>b </strong>c</p>")
        );
    }

    #[test]
    fn trims_around_breaks_and_drops_space_between_blocks() {
        assert_eq!(
            collapsed("\n<p>a <br> b</p>\n  <ul> <li> x </li> </ul>"),
            parse::html("<p>a<br>b</p><ul><li>x</li></ul>")
        );
    }

    #[test]
    fn leaves_preformatted_text_alone() {
        let html = "<pre><code>  fn  main() {\n    x\n}</code></pre>";
        assert_eq!(collapsed(html), parse::html(html));
    }
}
