use std::ops::RangeInclusive;

/// One item of a page list such as `1-3, 5, 7-end`; `end: None` means the last page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRange {
    pub start: u32,
    pub end: Option<u32>,
}

impl PageRange {
    /// `None` when `text` does not follow the `1-3, 5, 7-end` grammar.
    pub fn parse_list(text: &str) -> Option<Vec<PageRange>> {
        text.split(',').map(Self::parse).collect()
    }

    fn parse(item: &str) -> Option<PageRange> {
        let (start, end) = match item.split_once('-') {
            None => {
                let page = page(item)?;
                (page, Some(page))
            }
            Some((start, end)) if end.trim() == "end" => (page(start)?, None),
            Some((start, end)) => (page(start)?, Some(page(end)?)),
        };
        if end.is_some_and(|end| end < start) {
            return None;
        }
        Some(PageRange { start, end })
    }

    /// The pages of this range that exist in a document of `count` pages.
    pub fn pages(self, count: u32) -> RangeInclusive<u32> {
        self.start..=self.end.unwrap_or(count).min(count)
    }
}

fn page(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|n| *n >= 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_pages_ranges_and_end() {
        let ranges = PageRange::parse_list("1-3, 5, 7-end").unwrap();
        let pages: Vec<u32> = ranges.iter().flat_map(|range| range.pages(9)).collect();
        assert_eq!(pages, [1, 2, 3, 5, 7, 8, 9]);
    }

    #[test]
    fn pages_past_the_end_are_dropped() {
        let ranges = PageRange::parse_list("2-5, 8").unwrap();
        let pages: Vec<u32> = ranges.iter().flat_map(|range| range.pages(3)).collect();
        assert_eq!(pages, [2, 3]);
    }
    #[test]
    fn spaces_around_numbers_and_end_are_allowed() {
        let ranges = PageRange::parse_list(" 2 - 4 ,6- end ").unwrap();
        let expected = [
            PageRange {
                start: 2,
                end: Some(4),
            },
            PageRange {
                start: 6,
                end: None,
            },
        ];
        assert_eq!(ranges, expected);
    }
    #[test]
    fn invalid_lists_are_rejected() {
        for text in ["", "1,", "0", "3-1", "a", "1-2-3", "-2", "end", "1.5", "+2"] {
            assert_eq!(PageRange::parse_list(text), None, "{text:?}");
        }
    }
}
