// A fixed CDP function declaration. Arguments are passed separately by value.
// Runs in an isolated world in the validated frame.
pub const READ_PAGE: &str = r####"
async function readPage(operation, args, expected, remaining) {
  if (remaining > 0 && (operation === "wait_for" || operation === "wait_for_condition")) {
    const check = () => readPage(operation, args, expected, 0);
    const first = await check();
    if (first.matched || first.error) return first;
    // DOM changes wake us immediately. A timer covers CSS-only visibility changes.
    await new Promise(resolve => {
      const observer = new MutationObserver(finish);
      const timer = setTimeout(finish, Math.min(remaining, 300));
      function finish() { clearTimeout(timer); observer.disconnect(); resolve(); }
      observer.observe(document, {subtree:true,childList:true,attributes:true,characterData:true});
    });
    return check();
  }
  const {selector, format, maxLength} = args;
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
  function short(raw, n = 200) {
    return redact(String(raw ?? "")).slice(0, n).toWellFormed();
  }
  function visible(el) {
    if (!el) return false;
    const box = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return box.width > 0 && box.height > 0 && style.visibility !== "hidden" && style.display !== "none";
  }

  if (operation === "browser_shields_check") {
    const resources = performance.getEntriesByType("resource");
    const possible = [];
    for (const r of resources) {
      if (possible.length >= 30) break;
      if (r.transferSize !== 0 || r.decodedBodySize !== 0) continue;
      const url = new URL(r.name, location.href);
      if (/^https?:$/.test(url.protocol) && url.origin !== location.origin)
        possible.push(safeUrl(url));
    }
    return {
      userAgent: short(navigator.userAgent), url: safeUrl(current),
      totalResourcesLoaded: resources.length,
      possiblyBlockedOrCachedCrossOrigin: possible,
      note: "Resource timing cannot confirm blocking. Cache hits and timing restrictions can produce the same signal."
    };
  }

  if (operation === "wait_for_condition") {
    if (args.type === "url" && args.urlPattern)
      return {matched: safeUrl(current).includes(args.urlPattern), type: "url"};
    if (args.type !== "selector" || !selector) return {error: "invalid"};
    const el = document.querySelector(selector);
    const states = {attached: !!el, detached: !el, visible: visible(el), hidden: !visible(el)};
    return {matched: states[args.state], type: "selector", state: args.state};
  }

  if (operation === "query_elements") {
    if (!selector && !args.text) return {error: "invalid"};
    const elements = [];
    const needle = args.text?.toLowerCase();
    const pool = document.querySelectorAll(selector || "a,button,input,select,textarea,[role],h1,h2,h3,p,span,div");
    let scanned = 0;
    for (const el of pool) {
      if (elements.length >= args.limit) break;
      if (++scanned > 10000) return {error: "limit"};
      if (el.closest("#__browser_ai_border_overlay__,[data-browser-mcp-cursor],[data-browser-mcp-indicator],script,style,template,[contenteditable]")) continue;
      const shown = visible(el);
      const field = el.matches("input,textarea,select");
      const text = field || !shown || el.querySelector("textarea,select,[contenteditable],#__browser_ai_border_overlay__,[data-browser-mcp-cursor],[data-browser-mcp-indicator]")
        ? "" : redact((el.innerText || "").trim());
      if (needle && !text.toLowerCase().includes(needle)) continue;
      const box = el.getBoundingClientRect();
      const attr = k => short(el.getAttribute(k), 100) || undefined;
      elements.push({
        tag: el.tagName.toLowerCase(), id: attr("id"), className: attr("class"),
        role: attr("role"), name: attr("name"), type: attr("type"),
        href: el.matches("a[href]") && /^https?:$/.test(el.protocol) ? safeUrl(new URL(el.href)) : undefined,
        value: field ? "[REDACTED]" : undefined, text: short(text), visible: shown,
        rect: {x: Math.round(box.x), y: Math.round(box.y), width: Math.round(box.width), height: Math.round(box.height)}
      });
    }
    return {count: elements.length, elements};
  }

  const reader = operation === "extract_reader_content";
  const waiting = operation === "wait_for";
  const headings = [];
  let root;
  try {
    root = reader ? document.querySelector("article") || document.querySelector('main,[role="main"]') || document.body
                  : selector ? document.querySelector(selector) : document.body;
  } catch {
    return {error: "invalid"};
  }
  if (!root) return waiting ? {matched: false} : {error: "missing"};

  function excluded(el) {
    if (reader && el.matches("nav,aside,footer,[role=navigation]")) return true;
    if (el.matches("script,style,noscript,template,svg,input,textarea,select,iframe,object,embed,[contenteditable],#__browser_ai_border_overlay__,[data-browser-mcp-cursor],[data-browser-mcp-indicator]"))
      return true;
    if (waiting && !args.visible) return false;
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
    if (reader && heading && headings.length < 20 && !node.querySelector("textarea,select,[contenteditable]")) headings.push(short(node.innerText));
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
  if (waiting) return {matched: args.text.some(part => text.includes(part))};
  const content = text.slice(0, maxLength).replace(/[\ud800-\udbff]$/, "");
  return {
    ...(reader ? {headings} : {}),
    title: redact(document.title).slice(0, 160).toWellFormed(),
    url: safeUrl(current), truncated: text.length > maxLength, length: text.length, content
  };
}
"####;
