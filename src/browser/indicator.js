// The isolated realm and its idle timer belong to this document only.
function indicator({visible = true, color, status, agentName, chatScope}, expected) {
  if (window !== window.top || location.href.split("#")[0] !== expected.split("#")[0])
    throw Error();
  const key = Symbol.for("browser-mcp.indicator");
  let state = globalThis[key];
  if (!visible) {
    state?.remove();
    globalThis[Symbol.for("browser-mcp.cursor")]?.remove();
    return true;
  }
  if (!state?.host.isConnected) {
    state?.remove();
    const host = document.createElement("div");
    host.setAttribute("aria-hidden", "true");
    host.inert = true;
    host.style.cssText = "all:initial!important;position:fixed!important;inset:0!important;" +
      "display:block!important;pointer-events:none!important;z-index:2147483646!important";
    const root = host.attachShadow({mode:"closed"});
    const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const outline = document.createElement("div");
    outline.style.cssText = "position:absolute;inset:0;pointer-events:none;border-radius:10px;" +
      "box-shadow:inset 0 0 0 3px currentColor,inset 0 0 14px color-mix(in srgb,currentColor 28%,transparent);" +
      (reduced ? "" : "transition:color 180ms ease,opacity 180ms ease;");
    const badge = document.createElement("div");
    badge.style.cssText = "position:absolute;top:0;right:6%;padding:3px 12px 5px;" +
      "border-radius:0 0 12px 12px;pointer-events:none;color:white;" +
      "font:700 12px/16px system-ui,sans-serif;letter-spacing:.2px;white-space:nowrap;" +
      "box-shadow:0 3px 8px #261e3730;" +
      (reduced ? "" : "transition:background-color 180ms ease,color 180ms ease,transform 180ms ease;");
    badge.textContent = "✦  AI working now";
    root.append(outline, badge);
    if (!reduced) {
      badge.animate([{transform:"translateY(-100%)",opacity:0},{transform:"translateY(0)",opacity:1}], {
        duration: 180, easing: "ease-out"
      });
    }
    document.documentElement.append(host);
    state = globalThis[key] = {host, outline, badge, remove() {
      clearTimeout(this.timer);
      window.removeEventListener("pagehide", this.onHide);
      host.remove();
      if (globalThis[key] === this) delete globalThis[key];
    }};
    state.onHide = () => state.remove();
    window.addEventListener("pagehide", state.onHide, {once:true});
  }
  clearTimeout(state.timer);
  state.timer = setTimeout(() => state.remove(), 60000);
  if (!state.outline.style.color || color) {
    const accent = color || "#f96f61";
    state.outline.style.color = state.badge.style.backgroundColor = accent;
    const [r, g, b] = accent.slice(1).match(/../g).map(hex => parseInt(hex, 16));
    state.badge.style.color = 299*r + 587*g + 114*b >= 145000 ? "#261e37" : "white";
  }
  if (status) state.badge.textContent = "✦  " + Array.from(status).slice(0, 32).join("");
  const stamp = [Date.now(), agentName || "", chatScope || ""].join(":");
  state.host.setAttribute("data-browser-mcp-indicator", stamp);
  return true;
}
