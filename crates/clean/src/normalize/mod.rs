mod breaks;
mod bullets;
mod chars;
mod cleanup;
mod structure;
mod tables;
mod whitespace;

pub use bullets::starts_with_bullet;

use crate::dom::Node;

pub fn run(nodes: Vec<Node>) -> Vec<Node> {
    let nodes = chars::fix(nodes);
    let nodes = structure::simplify(nodes);
    let nodes = tables::repair(nodes);
    let nodes = structure::wrap_loose_inline(nodes);
    let nodes = cleanup::drop_empty(nodes);
    let nodes = breaks::fix(nodes);
    let nodes = bullets::fix(nodes);
    let nodes = whitespace::collapse(nodes);
    let nodes = cleanup::merge_adjacent(nodes);
    cleanup::unwrap_sole_paragraphs(nodes)
}
