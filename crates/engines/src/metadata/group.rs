/// The groups the view table sorts its rows into, in table order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Description,
    Author,
    Dates,
    Camera,
    Location,
    Software,
    Image,
    Media,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Group::Description => "Description",
            Group::Author => "Author",
            Group::Dates => "Dates",
            Group::Camera => "Camera",
            Group::Location => "Location",
            Group::Software => "Software",
            Group::Image => "Image",
            Group::Media => "Media",
        }
    }
}

/// `Group: Field` rows in group order, keeping the order within each group.
pub fn table(mut rows: Vec<(Group, String, String)>) -> Vec<(String, String)> {
    rows.sort_by_key(|row| row.0);
    rows.into_iter()
        .map(|(group, name, value)| (format!("{}: {name}", group.label()), value))
        .collect()
}
