// mutool run organize.js <input> <output> <PageEdit JSON> [password]
var input = scriptArgs[0];
var output = scriptArgs[1];
var pages = JSON.parse(scriptArgs[2]).pages;
var doc = Document.openDocument(input);
if (doc.needsPassword() && !doc.authenticatePassword(scriptArgs[3] || "")) {
  throw new Error("cannot authenticate password");
}
var pdf = doc.asPDF();
var turns = pages.map(function (op) {
  var current = pdf.findPage(op.page - 1).getInheritable("Rotate");
  return (current ? current.valueOf() : 0) + op.rotate;
});
pdf.rearrangePages(pages.map(function (op) { return op.page - 1; }));
turns.forEach(function (turn, index) {
  pdf.findPage(index).put("Rotate", ((turn % 360) + 360) % 360);
});
pdf.save(output, "garbage,compress");
