// Observe only the top-level indicator. Never send titles, URLs or page text.
let current = null;
const observer = new MutationObserver(watch);

function watch() {
  const root = document.documentElement;
  observer.disconnect();
  if (!root) {
    observer.observe(document, {childList: true});
    return;
  }
  observer.observe(root, {childList: true});
  const marker = root.querySelector(":scope > div[data-browser-mcp-indicator][inert][aria-hidden=true]");
  if (marker) observer.observe(marker, {attributeFilter: ["data-browser-mcp-indicator"]});
  const stamp = marker?.getAttribute("data-browser-mcp-indicator") || null;
  if (stamp === current) return;
  current = stamp;
  const agentName = stamp?.match(/^\d+:(Codex|Claude|Antigravity|OpenCode)$/)?.[1];
  chrome.runtime.sendMessage({active: Boolean(stamp), agentName}).catch(() => {});
}
watch();
