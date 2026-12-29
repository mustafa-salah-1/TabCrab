// A fixed CDP function declaration. Arguments are passed separately by value.
// Runs in an isolated world in the main frame only.
function readPage({selector, format, maxLength}, expected) {
  const current = new URL(location.href);
  current.hash = "";
  const target = new URL(expected);
  target.hash = "";
  if (!["http:", "https:"].includes(current.protocol) || current.href !== target.href)
    return {error: "changed"};

  function safeUrl(url) {
    url.username = url.password = url.search = url.hash = "";
    return url.href.slice(0, 1024);
  }
  function redact(text) {
    return text.replace(/(?:\b(?:set-cookie|cookie|(?:proxy-)?authorization|password)\s*[:=]|\bbearer\s+|wss?:\/\/)[^\r\n]*/gi, "[redacted]");
  }
  let root;
  try {
    root = selector ? document.querySelector(selector) : document.body;
  } catch {
    return {error: "invalid"};
  }
  if (!root) return {error: "missing"};

  function excluded(el) {
    if (el.matches("script, style, noscript, template, svg, input, textarea, select, iframe, object, embed, [hidden], [contenteditable], #__brave_ai_border_overlay__"))
      return true;
    const style = getComputedStyle(el);
    return style.display === "none" || style.visibility === "hidden";
  }
  for (let el = root.parentElement; el; el = el.parentElement)
    if (excluded(el)) return {error: "invalid"};

  const markdown = format === "markdown";
  const chunks = [];
  let nodes = 0, size = 0;
  function append(text) {
    size += text.length;
    if (size > 2000000) throw new Error();
    chunks.push(text);
  }
  function walk(node, depth, pre) {
    if (++nodes > 50000 || depth > 200) throw new Error();
    if (node.nodeType === 3) {
      append(pre ? node.data : node.data.replace(/\s+/g, " "));
      return;
    }
    if (node.nodeType !== 1 || excluded(node)) return;
    const tag = node.tagName;
    const heading = /^H[1-6]$/.test(tag);
    const block = heading || /^(P|DIV|LI|PRE|BLOCKQUOTE|SECTION|ARTICLE|TR|BR|MAIN|HEADER|FOOTER)$/.test(tag);
    if (block) append("\n");
    let suffix = "";
    if (markdown) {
      if (heading) append("#".repeat(Number(tag[1])) + " ");
      if (tag === "LI") append("- ");
      if (tag === "BLOCKQUOTE") append("> ");
      if (tag === "PRE") { append("```\n"); suffix = "\n```"; }
      if (tag === "CODE" && !pre) { append("`"); suffix = "`"; }
      if (tag === "A" && node.hasAttribute("href") && /^https?:$/.test(node.protocol)) {
        append("[");
        suffix = "](" + safeUrl(new URL(node.href)) + ")";
      }
    }
    for (const child of node.childNodes) walk(child, depth + 1, pre || tag === "PRE");
    append(suffix);
    if (block && tag !== "BR") append("\n");
  }
  try { walk(root, 0, false); } catch { return {error: "limit"}; }
  const text = redact(chunks.join("").replace(/\n{3,}/g, "\n\n").trim()).toWellFormed();
  const content = text.slice(0, maxLength).replace(/[\ud800-\udbff]$/, "");
  return {
    title: redact(document.title).slice(0, 160).toWellFormed(),
    url: safeUrl(current), truncated: text.length > maxLength, length: text.length, content
  };
}
