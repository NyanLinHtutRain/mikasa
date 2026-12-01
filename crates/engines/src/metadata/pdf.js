// mutool run pdf.js <input> <read|edit|remove> <output> <edit JSON file> [password]
var action = scriptArgs[1];
var output = scriptArgs[2];
var doc = Document.openDocument(scriptArgs[0]);
if (doc.needsPassword() && !doc.authenticatePassword(scriptArgs[4] || "")) {
  throw new Error("cannot authenticate password");
}
var pdf = doc.asPDF();
var trailer = pdf.getTrailer();
var root = trailer.get("Root");
var info = trailer.get("Info");
var xmp = root.get("Metadata");
function text(value) {
  value = value.resolve();
  return value.isString() ? value.asString() : value.toString().replace(/^\//, "");
}
if (action === "read") {
  var fields = [];
  if (info && info.isDictionary()) {
    info.forEach(function (value, key) { fields.push([key, text(value)]); });
  }
  var packet = xmp && xmp.isStream() ? xmp.readStream().asString() : null;
  print(JSON.stringify({ info: fields, xmp: packet }));
} else if (action === "edit") {
  var edit = JSON.parse(read(scriptArgs[3]));
  if (!info || !info.isDictionary()) {
    info = pdf.addObject(pdf.newDictionary());
    trailer.put("Info", info);
  }
  edit.info.forEach(function (field) { info.put(field[0], pdf.newString(field[1])); });
  if (edit.xmp !== null) {
    xmp.writeStream(edit.xmp);
  }
  pdf.save(output, "garbage");
} else {
  trailer.delete("Info");
  for (var page = 0; page < pdf.countPages(); page++) {
    pdf.findPage(page).delete("Thumb");
  }
  for (var number = 1; number < pdf.countObjects(); number++) {
    var object = pdf.newIndirect(number, 0).resolve();
    if (object && object.isDictionary()) {
      object.delete("Metadata");
    }
  }
  pdf.save(output, "garbage");
}
