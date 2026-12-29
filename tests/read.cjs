// Optional offline DOM test. jsdom is only needed for development.
const {JSDOM} = require("jsdom");
const {readFileSync} = require("node:fs");
const assert = require("node:assert/strict");
const url = "http://127.0.0.1:9876/?secret=fixture#hash";
const dom = new JSDOM(readFileSync(__dirname + "/page.html", "utf8"), {
  url, runScripts: "outside-only",
});
const readPage = dom.window.eval("(" + readFileSync(__dirname + "/../src/tools/read.js", "utf8") + ")");
const before = dom.serialize();
function read(options, expected = url) {
  return readPage({maxLength: 20000, format: "markdown", ...options}, expected);
}
const page = read();
assert.match(page.content, /# Local fixture/);
assert.match(page.content, /- First/);
assert.ok(page.content.includes("[Continue](http://127.0.0.1:9876/next)"));
assert.doesNotMatch(JSON.stringify(page), /fixture-(password|private|token|cookie|overlay)|secret|hidden fixture/);
assert.equal(page.length, page.content.length);
assert.equal(page.truncated, false);
assert.equal(read({selector:"#known"}).content, "Read this page");
assert.equal(read({selector:"#unicode", maxLength:2}).content, "A");
assert.equal(read({selector:"#known", maxLength:4}).truncated, true);
assert.equal(read({selector:"input"}).content, "");
assert.equal(read({selector:".absent"}).error, "missing");
assert.equal(read({selector:"["}).error, "invalid");
assert.equal(read({}, "http://other.test").error, "changed");
assert.doesNotMatch(read({format:"text"}).content, /# Local|\[Continue\]/);
assert.equal(dom.serialize(), before);
dom.window.close();
console.log("DOM extraction, limits, redaction and unchanged page OK");
