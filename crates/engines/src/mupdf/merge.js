// mutool run merge.js <output> <input> <password> [<input> <password> ...]
var merged = new PDFDocument();
for (var i = 1; i < scriptArgs.length; i += 2) {
  var doc = Document.openDocument(scriptArgs[i]);
  if (doc.needsPassword() && !doc.authenticatePassword(scriptArgs[i + 1])) {
    throw new Error("cannot authenticate password");
  }
  var pdf = doc.asPDF();
  var map = merged.newGraftMap();
  for (var page = 0; page < pdf.countPages(); page++) {
    map.graftPage(-1, pdf, page);
  }
}
merged.save(scriptArgs[0], "garbage,compress");
