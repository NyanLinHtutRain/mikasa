use mikasa_core::operations::{OperationGroup, Registry};

const MAX_DESCRIPTION: usize = 70;

#[test]
fn every_tool_has_a_short_description() {
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let tools: Vec<_> = registry
        .descriptors()
        .filter(|descriptor| descriptor.group == OperationGroup::Tools)
        .collect();
    assert!(!tools.is_empty());
    for tool in tools {
        let length = tool.description.chars().count();
        assert!(
            (1..=MAX_DESCRIPTION).contains(&length),
            "{} has a description of {length} characters",
            tool.id
        );
    }
}
