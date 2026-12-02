use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    Image,
    Video,
    Audio,
    Pdf,
    Document,
    Slides,
    Spreadsheet,
    Subtitle,
    Archive,
}

impl Family {
    pub const ALL: [Family; 9] = [
        Family::Image,
        Family::Video,
        Family::Audio,
        Family::Pdf,
        Family::Document,
        Family::Slides,
        Family::Spreadsheet,
        Family::Subtitle,
        Family::Archive,
    ];

    /// Name of the lucide-react icon shown for this family.
    pub fn icon(self) -> &'static str {
        match self {
            Family::Image => "Image",
            Family::Video => "Film",
            Family::Audio => "AudioLines",
            Family::Pdf => "FileText",
            Family::Document => "FileType",
            Family::Slides => "Presentation",
            Family::Spreadsheet => "Sheet",
            Family::Subtitle => "Captions",
            Family::Archive => "Archive",
        }
    }

    pub fn category(self) -> Category {
        match self {
            Family::Image => Category::Image,
            Family::Video => Category::Video,
            Family::Audio => Category::Audio,
            Family::Pdf => Category::Pdf,
            Family::Document | Family::Slides | Family::Spreadsheet => Category::Office,
            Family::Subtitle => Category::Subtitle,
            Family::Archive => Category::Archive,
        }
    }
}

/// A Home screen category. Office files groups three families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Image,
    Video,
    Audio,
    Pdf,
    Office,
    Subtitle,
    Archive,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Image,
        Category::Video,
        Category::Audio,
        Category::Pdf,
        Category::Office,
        Category::Subtitle,
        Category::Archive,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Image => "Images",
            Category::Video => "Video",
            Category::Audio => "Audio",
            Category::Pdf => "PDF",
            Category::Office => "Office files",
            Category::Subtitle => "Subtitles",
            Category::Archive => "Archives",
        }
    }

    /// Name of the lucide-react icon shown for this category.
    pub fn icon(self) -> &'static str {
        match self {
            Category::Image => "Image",
            Category::Video => "Film",
            Category::Audio => "AudioLines",
            Category::Pdf => "FileText",
            Category::Office => "FileStack",
            Category::Subtitle => "Captions",
            Category::Archive => "Archive",
        }
    }

    /// One plain line shown under the label on Home.
    pub fn description(self) -> &'static str {
        match self {
            Category::Image => "Convert, resize, crop and tidy pictures",
            Category::Video => "Convert, trim, join and compress videos",
            Category::Audio => "Convert, trim, normalize and change speed",
            Category::Pdf => "Merge, split, protect and compress PDFs",
            Category::Office => "Word, PowerPoint and Excel to PDF and more",
            Category::Subtitle => "Convert subtitles between SRT, VTT and more",
            Category::Archive => "Create ZIP and TAR, or open ZIP, RAR and 7Z",
        }
    }

    pub fn families(self) -> &'static [Family] {
        match self {
            Category::Image => &[Family::Image],
            Category::Video => &[Family::Video],
            Category::Audio => &[Family::Audio],
            Category::Pdf => &[Family::Pdf],
            Category::Office => &[Family::Document, Family::Slides, Family::Spreadsheet],
            Category::Subtitle => &[Family::Subtitle],
            Category::Archive => &[Family::Archive],
        }
    }

    /// Extensions of every format in this category, without duplicates.
    pub fn extensions(self) -> Vec<&'static str> {
        let families = self.families();
        let mut extensions = Vec::new();
        for ext in Format::ALL
            .iter()
            .filter(|f| families.contains(&f.family()))
            .flat_map(|f| f.extensions())
        {
            if !extensions.contains(ext) {
                extensions.push(*ext);
            }
        }
        extensions
    }

    pub fn info(self) -> CategoryInfo {
        CategoryInfo {
            id: self,
            label: self.label().into(),
            icon: self.icon().into(),
            description: self.description().into(),
            extensions: self.extensions().into_iter().map(Into::into).collect(),
        }
    }
}

/// A Home screen category with the extensions its file picker accepts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CategoryInfo {
    pub id: Category,
    pub label: String,
    pub icon: String,
    pub description: String,
    pub extensions: Vec<String>,
}

struct Spec {
    id: &'static str,
    label: &'static str,
    family: Family,
    extensions: &'static [&'static str],
    mimes: &'static [&'static str],
}

macro_rules! formats {
    ($($variant:ident: $id:literal, $label:literal, $family:ident, [$($ext:literal),+], [$($mime:literal),+];)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
        pub enum Format {
            $(#[serde(rename = $id)] $variant,)+
        }

        impl Format {
            pub const ALL: &[Format] = &[$(Format::$variant),+];

            fn spec(self) -> &'static Spec {
                match self {
                    $(Format::$variant => &Spec {
                        id: $id,
                        label: $label,
                        family: Family::$family,
                        extensions: &[$($ext),+],
                        mimes: &[$($mime),+],
                    },)+
                }
            }
        }
    };
}

// Extra MIME entries after the first are the strings the `infer` crate reports.
formats! {
    Jpg: "jpg", "JPG", Image, ["jpg", "jpeg"], ["image/jpeg"];
    Png: "png", "PNG", Image, ["png"], ["image/png"];
    Webp: "webp", "WebP", Image, ["webp"], ["image/webp"];
    Heic: "heic", "HEIC", Image, ["heic", "heif"], ["image/heic", "image/heif"];
    Tiff: "tiff", "TIFF", Image, ["tiff", "tif"], ["image/tiff"];
    Avif: "avif", "AVIF", Image, ["avif"], ["image/avif"];
    Bmp: "bmp", "BMP", Image, ["bmp"], ["image/bmp"];
    Gif: "gif", "GIF", Image, ["gif"], ["image/gif"];
    Svg: "svg", "SVG", Image, ["svg"], ["image/svg+xml"];
    Dng: "dng", "DNG", Image, ["dng"], ["image/x-adobe-dng"];
    Cr2: "cr2", "CR2", Image, ["cr2"], ["image/x-canon-cr2"];
    Cr3: "cr3", "CR3", Image, ["cr3"], ["image/x-canon-cr3"];
    Nef: "nef", "NEF", Image, ["nef"], ["image/x-nikon-nef"];
    Arw: "arw", "ARW", Image, ["arw"], ["image/x-sony-arw"];
    Raf: "raf", "RAF", Image, ["raf"], ["image/x-fuji-raf"];
    Orf: "orf", "ORF", Image, ["orf"], ["image/x-olympus-orf"];
    Rw2: "rw2", "RW2", Image, ["rw2"], ["image/x-panasonic-rw2"];
    Pef: "pef", "PEF", Image, ["pef"], ["image/x-pentax-pef"];
    Srw: "srw", "SRW", Image, ["srw"], ["image/x-samsung-srw"];
    Mp4: "mp4", "MP4", Video, ["mp4"], ["video/mp4"];
    Mov: "mov", "MOV", Video, ["mov"], ["video/quicktime"];
    Mkv: "mkv", "MKV", Video, ["mkv"], ["video/x-matroska"];
    Webm: "webm", "WebM", Video, ["webm"], ["video/webm"];
    Avi: "avi", "AVI", Video, ["avi"], ["video/x-msvideo"];
    Wmv: "wmv", "WMV", Video, ["wmv"], ["video/x-ms-wmv"];
    M4v: "m4v", "M4V", Video, ["m4v"], ["video/x-m4v"];
    Flv: "flv", "FLV", Video, ["flv"], ["video/x-flv"];
    Mpeg: "mpeg", "MPEG", Video, ["mpg", "mpeg", "ts", "m2ts", "mts"], ["video/mpeg", "video/mp2t"];
    ThreeGp: "3gp", "3GP", Video, ["3gp"], ["video/3gpp"];
    Mp3: "mp3", "MP3", Audio, ["mp3"], ["audio/mpeg"];
    M4a: "m4a", "M4A", Audio, ["m4a", "aac"], ["audio/mp4", "audio/m4a", "audio/aac"];
    Wav: "wav", "WAV", Audio, ["wav"], ["audio/wav", "audio/x-wav"];
    Flac: "flac", "FLAC", Audio, ["flac"], ["audio/flac", "audio/x-flac"];
    Ogg: "ogg", "OGG", Audio, ["ogg", "oga"], ["audio/ogg"];
    Opus: "opus", "Opus", Audio, ["opus"], ["audio/opus"];
    Aiff: "aiff", "AIFF", Audio, ["aiff", "aif"], ["audio/aiff", "audio/x-aiff"];
    Wma: "wma", "WMA", Audio, ["wma"], ["audio/x-ms-wma"];
    Alac: "alac", "ALAC", Audio, ["m4a"], ["audio/mp4"];
    Pdf: "pdf", "PDF", Pdf, ["pdf"], ["application/pdf"];
    PdfA: "pdfa", "PDF/A", Pdf, ["pdf"], ["application/pdf"];
    Docx: "docx", "DOCX", Document, ["docx"], ["application/vnd.openxmlformats-officedocument.wordprocessingml.document"];
    Odt: "odt", "ODT", Document, ["odt"], ["application/vnd.oasis.opendocument.text"];
    Rtf: "rtf", "RTF", Document, ["rtf"], ["application/rtf"];
    Rtfd: "rtfd", "RTFD", Document, ["rtfd"], ["application/x-rtfd"];
    Markdown: "md", "Markdown", Document, ["md", "markdown"], ["text/markdown"];
    Txt: "txt", "TXT", Document, ["txt", "text"], ["text/plain"];
    Html: "html", "HTML", Document, ["html", "htm"], ["text/html"];
    Epub: "epub", "EPUB", Document, ["epub"], ["application/epub+zip"];
    Pages: "pages", "Pages", Document, ["pages"], ["application/vnd.apple.pages"];
    Pptx: "pptx", "PPTX", Slides, ["pptx"], ["application/vnd.openxmlformats-officedocument.presentationml.presentation"];
    Ppt: "ppt", "PPT", Slides, ["ppt"], ["application/vnd.ms-powerpoint"];
    Odp: "odp", "ODP", Slides, ["odp"], ["application/vnd.oasis.opendocument.presentation"];
    Keynote: "key", "Keynote", Slides, ["key"], ["application/vnd.apple.keynote"];
    Xlsx: "xlsx", "XLSX", Spreadsheet, ["xlsx"], ["application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"];
    Xls: "xls", "XLS", Spreadsheet, ["xls"], ["application/vnd.ms-excel"];
    Ods: "ods", "ODS", Spreadsheet, ["ods"], ["application/vnd.oasis.opendocument.spreadsheet"];
    Csv: "csv", "CSV", Spreadsheet, ["csv"], ["text/csv"];
    Tsv: "tsv", "TSV", Spreadsheet, ["tsv", "tab"], ["text/tab-separated-values"];
    Srt: "srt", "SRT", Subtitle, ["srt"], ["application/x-subrip"];
    Vtt: "vtt", "VTT", Subtitle, ["vtt"], ["text/vtt"];
    Ass: "ass", "ASS", Subtitle, ["ass", "ssa"], ["text/x-ssa"];
    Zip: "zip", "ZIP", Archive, ["zip"], ["application/zip"];
    Tar: "tar", "TAR", Archive, ["tar"], ["application/x-tar"];
    TarGz: "targz", "TAR.GZ", Archive, ["tar.gz", "tgz"], ["application/x-gtar"];
    Gz: "gz", "GZ", Archive, ["gz"], ["application/gzip"];
    Rar: "rar", "RAR", Archive, ["rar"], ["application/vnd.rar"];
    SevenZ: "7z", "7Z", Archive, ["7z"], ["application/x-7z-compressed"];
}

impl Format {
    /// Stable lowercase identifier, equal to the serialized name.
    pub fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn label(self) -> &'static str {
        self.spec().label
    }

    pub fn family(self) -> Family {
        self.spec().family
    }

    /// File extensions without the dot; the first is used for new files.
    pub fn extensions(self) -> &'static [&'static str] {
        self.spec().extensions
    }

    pub fn mime(self) -> &'static str {
        self.spec().mimes[0]
    }

    pub fn mimes(self) -> &'static [&'static str] {
        self.spec().mimes
    }

    pub fn from_extension(ext: &str) -> Option<Format> {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        Self::ALL
            .iter()
            .copied()
            .find(|f| f.extensions().contains(&ext.as_str()))
    }

    /// Format named by a file name's extension, including double extensions like `.tar.gz`.
    pub fn from_file_name(name: &str) -> Option<Format> {
        let lower = name.to_ascii_lowercase();
        lower
            .match_indices('.')
            .find_map(|(i, _)| Self::from_extension(&lower[i + 1..]))
    }

    pub fn from_mime(mime: &str) -> Option<Format> {
        Self::ALL
            .iter()
            .copied()
            .find(|f| f.mimes().contains(&mime))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_and_labels_are_unique() {
        let ids: HashSet<_> = Format::ALL.iter().map(|f| f.id()).collect();
        let labels: HashSet<_> = Format::ALL.iter().map(|f| f.label()).collect();
        assert_eq!(ids.len(), Format::ALL.len());
        assert_eq!(labels.len(), Format::ALL.len());
    }

    #[test]
    fn every_format_has_extensions_and_mimes() {
        for format in Format::ALL {
            assert!(!format.extensions().is_empty(), "{format:?}");
            assert!(!format.mimes().is_empty(), "{format:?}");
        }
    }

    #[test]
    fn id_is_the_serialized_name() {
        use serde::de::IntoDeserializer;
        use serde::de::value::{Error, StrDeserializer};
        for &format in Format::ALL {
            let de: StrDeserializer<Error> = format.id().into_deserializer();
            assert_eq!(Format::deserialize(de).ok(), Some(format));
        }
    }

    #[test]
    fn extension_lookup_prefers_first_in_table() {
        assert_eq!(Format::from_extension("PDF"), Some(Format::Pdf));
        assert_eq!(Format::from_extension("m4a"), Some(Format::M4a));
        assert_eq!(Format::from_extension(".jpeg"), Some(Format::Jpg));
        assert_eq!(Format::from_extension("exe"), None);
    }

    #[test]
    fn category_extensions_cover_their_formats_once() {
        assert_eq!(Category::Pdf.extensions(), ["pdf"]);
        let audio = Category::Audio.extensions();
        assert_eq!(audio.iter().filter(|e| **e == "m4a").count(), 1);
        for format in Format::ALL {
            let extensions = format.family().category().extensions();
            assert!(format.extensions().iter().all(|e| extensions.contains(e)));
        }
    }

    #[test]
    fn every_family_is_in_exactly_one_category() {
        for family in Family::ALL {
            let owners = Category::ALL
                .iter()
                .filter(|c| c.families().contains(&family))
                .count();
            assert_eq!(owners, 1, "{family:?}");
            assert!(family.category().families().contains(&family));
        }
    }

    #[test]
    fn office_files_merge_documents_slides_and_spreadsheets() {
        assert_eq!(
            Category::Office.families(),
            [Family::Document, Family::Slides, Family::Spreadsheet]
        );
        let extensions = Category::Office.extensions();
        for ext in ["docx", "pptx", "xlsx", "ods"] {
            assert!(extensions.contains(&ext), "{ext}");
        }
        assert_eq!(Category::Office.label(), "Office files");
        assert_eq!(
            Category::Office.description(),
            "Word, PowerPoint and Excel to PDF and more"
        );
    }

    #[test]
    fn categories_are_listed_in_home_order_without_the_merged_names() {
        let labels: Vec<_> = Category::ALL.iter().map(|c| c.label()).collect();
        assert_eq!(
            labels,
            [
                "Images",
                "Video",
                "Audio",
                "PDF",
                "Office files",
                "Subtitles",
                "Archives"
            ]
        );
    }

    #[test]
    fn descriptions_are_short_single_lines() {
        for category in Category::ALL {
            let description = category.description();
            assert!(!description.is_empty(), "{category:?}");
            assert!(description.chars().count() <= 60, "{category:?}");
            assert!(!description.contains('\n'), "{category:?}");
        }
    }

    #[test]
    fn file_name_lookup_handles_double_extensions() {
        assert_eq!(Format::from_file_name("a.b.tar.gz"), Some(Format::TarGz));
        assert_eq!(Format::from_file_name("notes.gz"), Some(Format::Gz));
        assert_eq!(Format::from_file_name("photo.JPG"), Some(Format::Jpg));
        assert_eq!(Format::from_file_name("README"), None);
    }
}
