use super::{Setup, options, setup};
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{JobOutput, OptionValues};
use std::fs;
use std::path::{Path, PathBuf};

const XMP: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmp="http://ns.adobe.com/xap/1.0/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Report</rdf:li></rdf:Alt></dc:title><xmp:CreatorTool>Writer</xmp:CreatorTool></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#;

const TAG: &str = r#"var pdf = Document.openDocument(scriptArgs[0]).asPDF();
var info = pdf.addObject(pdf.newDictionary());
info.put("Title", pdf.newString("Report"));
info.put("Author", pdf.newString("Ada"));
info.put("CreationDate", pdf.newString("D:20240531143000+02'00'"));
pdf.getTrailer().put("Info", info);
var xmp = pdf.addStream(read(scriptArgs[2]), { Type: "Metadata", Subtype: "XML" });
pdf.getTrailer().get("Root").put("Metadata", xmp);
pdf.findPage(0).put("Thumb", pdf.addStream("thumbnail", {}));
pdf.save(scriptArgs[1], "");
"#;

impl Setup {
    /// A one-page PDF with Info, an XMP packet and a page thumbnail.
    fn tagged_pdf(&self) -> PathBuf {
        let pdf = self.pdf(1);
        fs::write(self.path("tag.js"), TAG).unwrap();
        fs::write(self.path("xmp.xml"), XMP).unwrap();
        let args = ["run", "tag.js", "doc.pdf", "report.pdf", "xmp.xml"];
        self.mutool(&args.map(String::from));
        fs::remove_file(pdf).unwrap();
        self.path("report.pdf")
    }

    async fn metadata(&mut self, pdf: &Path, options: OptionValues) -> JobOutput {
        self.start_operation("meta.edit", pdf, options);
        let job = self.next(JobStatus::Done).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        job.output.unwrap()
    }

    async fn view(&mut self, pdf: &Path) -> Vec<(String, String)> {
        let output = self.metadata(pdf, options(&[("action", "view")])).await;
        output.table.unwrap_or_default()
    }

    fn show(&self, pdf: &Path, path: &str) -> String {
        self.mutool_output(&["show", pdf.to_str().unwrap(), path])
    }
}

fn row<'a>(table: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let found = table.iter().find(|(field, _)| field == name);
    found.map(|(_, value)| value.as_str())
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn pdf_view_lists_info_and_xmp_fields() {
    let mut setup = setup();
    let pdf = setup.tagged_pdf();
    let table = setup.view(&pdf).await;
    assert_eq!(row(&table, "Description: Title"), Some("Report"));
    assert_eq!(row(&table, "Author: Author"), Some("Ada"));
    let created = row(&table, "Dates: Created");
    assert_eq!(created, Some("2024-05-31 14:30:00 +02:00"));
    assert_eq!(row(&table, "Description: dc:title"), Some("Report"));
    assert_eq!(row(&table, "Software: xmp:CreatorTool"), Some("Writer"));
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn pdf_edit_sets_info_and_xmp_and_keeps_the_rest() {
    let mut setup = setup();
    let pdf = setup.tagged_pdf();
    let original = fs::read(&pdf).unwrap();
    let chosen = options(&[
        ("action", "edit"),
        ("title", "Q2 report"),
        ("description", "Sales"),
        ("keywords", "sales, q2"),
    ]);
    let output = setup.metadata(&pdf, chosen).await.files.remove(0);
    assert_eq!(output, setup.path("report-tagged.pdf"));
    assert_eq!(fs::read(&pdf).unwrap(), original);
    let info = setup.show(&output, "trailer/Info");
    let entries = ["/Title (Q2 report)", "/Author (Ada)", "/Subject (Sales)"];
    for entry in entries.iter().chain(&["/Keywords (sales, q2)"]) {
        assert!(info.contains(entry), "{info}");
    }
    let table = setup.view(&output).await;
    assert_eq!(row(&table, "Description: dc:title"), Some("Q2 report"));
    assert_eq!(row(&table, "Description: dc:description"), Some("Sales"));
    assert_eq!(row(&table, "Description: dc:subject"), Some("sales, q2"));
    assert_eq!(row(&table, "Description: pdf:Keywords"), Some("sales, q2"));
    assert_eq!(row(&table, "Software: xmp:CreatorTool"), Some("Writer"));
    assert_eq!(setup.pages(&output), [("Page 1".to_string(), 0)]);
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn pdf_remove_all_drops_info_xmp_and_thumbnails() {
    let mut setup = setup();
    let pdf = setup.tagged_pdf();
    let output = setup.metadata(&pdf, options(&[("action", "remove")])).await;
    let output = &output.files[0];
    assert_eq!(output, &setup.path("report-stripped.pdf"));
    let trailer = setup.show(output, "trailer");
    assert!(!trailer.contains("/Info"), "{trailer}");
    assert!(!setup.show(output, "Root").contains("/Metadata"));
    assert!(!setup.show(output, "pages").contains("/Thumb"));
    let viewed = setup.metadata(output, options(&[("action", "view")])).await;
    assert_eq!(viewed.text.as_deref(), Some("This file has no metadata."));
    assert_eq!(setup.pages(output), [("Page 1".to_string(), 0)]);
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn protected_pdf_metadata_asks_for_the_password() {
    let mut setup = setup();
    let locked = setup.lock(&setup.tagged_pdf(), "secret");
    let id = setup.start_operation("meta.edit", &locked, options(&[("action", "view")]));
    setup.next(JobStatus::WaitingForPassword).await;
    setup.runner.answer_password(id, "secret".into());
    let job = setup.next(JobStatus::Done).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let table = job.output.unwrap().table.unwrap();
    assert_eq!(row(&table, "Author: Author"), Some("Ada"));
}
