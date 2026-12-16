// The StokesForge graph as an OnlyOffice object (#611).
//
// The object's data (a string) is the text of the graph's data in a PNG exported with
// "Include data" (base64 of the envelope, `docs/persistence.md` § Graph payload); its picture
// is that PNG, so a document still gives its graph to File > Open (#578). A double-click on
// the object starts this plugin with the data; the plugin hands it to the local bridge
// (`stokesforge-ole.exe --onlyoffice`, which starts StokesForge on it) and puts each update the
// graph is saved with back into the object, one undo step per update.
var BRIDGE = "http://127.0.0.1:36611";
var START_URL = "stokesforge-onlyoffice://start";
var GUID = "asc.{4F7D2A60-9B1E-4C35-8A6D-2E0B5C3F7A11}";
var KEYWORD = "StokesForge Graph\0";
var INSERT_WIDTH_MM = 120;
var MM_PER_PX = 25.4 / 96;

function say(text) { document.getElementById("message").textContent = text; }
function ascii(bytes) {
  var text = "";
  for (var i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return text;
}
function dataUrl(png) { return "data:image/png;base64," + btoa(ascii(png)); }

// The data text of a PNG exported from StokesForge, or null.
function pngData(png) {
  var view = new DataView(png.buffer, png.byteOffset, png.byteLength);
  for (var at = 8; at + 12 <= png.length; at += 12 + view.getUint32(at)) {
    var kind = ascii(png.subarray(at + 4, at + 8)), size = view.getUint32(at);
    if (kind === "iTXt" && ascii(png.subarray(at + 8, at + 8 + KEYWORD.length)) === KEYWORD) {
      return ascii(png.subarray(at + 8 + KEYWORD.length + 4, at + 8 + size));
    }
    if (kind === "IEND") break;
  }
  return null;
}
function pngRatio(png) {
  var view = new DataView(png.buffer, png.byteOffset, png.byteLength);
  return view.getUint32(20) / view.getUint32(16);
}

function request(method, path, body, done) {
  var xhr = new XMLHttpRequest();
  xhr.open(method, BRIDGE + path, true);
  xhr.responseType = "arraybuffer";
  xhr.onload = function () { done(xhr.status, new Uint8Array(xhr.response)); };
  xhr.onerror = function () { done(0, null); };
  xhr.send(body || null);
}
// The bridge may not run yet: ask the system to start it (the URL scheme the installer
// of Preferences registered), then wait for it.
function withBridge(done, tries) {
  tries = tries === undefined ? 15 : tries;
  request("GET", "/ping", null, function (status) {
    if (status === 200) return done(true);
    if (tries === 15) window.open(START_URL);
    if (tries === 0) return done(false);
    setTimeout(function () { withBridge(done, tries - 1); }, 700);
  });
}

// Insert: a PNG with data becomes an object.
function insert(file) {
  var reader = new FileReader();
  reader.onload = function () {
    var png = new Uint8Array(reader.result), data = pngData(png);
    if (!data) return say("This PNG has no StokesForge data. Export the graph with Include data.");
    var width = INSERT_WIDTH_MM, height = width * pngRatio(png);
    window.Asc.plugin.executeMethod("AddOleObject", [{
      guid: GUID, data: data, imgSrc: dataUrl(png), select: true,
      width: width, height: height,
      widthPix: Math.round(width / MM_PER_PX), heightPix: Math.round(height / MM_PER_PX)
    }], function () { window.Asc.plugin.executeCommand("close", ""); });
  };
  reader.readAsArrayBuffer(file);
}

// Edit: a double-click started this plugin on an object.
function edit(data) {
  var info = window.Asc.plugin.info;
  var close = function () { window.Asc.plugin.executeCommand("close", ""); };
  withBridge(function (running) {
    if (!running) return close();
    request("POST", "/edit", data, function (status, body) {
      if (status !== 200) return close();
      var id = JSON.parse(ascii(body)).id;
      (function next() {
        request("GET", "/update?id=" + id, null, function (code, png) {
          if (code === 204) return next();              // nothing yet: the bridge answers after 20 s
          if (code !== 200) return close();             // the graph window is closed
          var text = pngData(png), height = info.width * pngRatio(png);
          if (!text) return next();
          window.Asc.plugin.executeMethod("EditOleObject", [{
            guid: GUID, objectId: info.objectId, data: text, imgSrc: dataUrl(png),
            width: info.width, height: height,
            widthPix: Math.round(info.width / MM_PER_PX), heightPix: Math.round(height / MM_PER_PX)
          }], next);
        });
      })();
    });
  });
}

window.Asc.plugin.init = function (data) {
  var info = window.Asc.plugin.info;
  document.getElementById("file").onchange = function () { if (this.files[0]) insert(this.files[0]); };
  if (data && info.objectId) {
    document.getElementById("insert").style.display = "none";
    edit(data);
  }
};
window.Asc.plugin.button = function () {};
