// Runs only in the automation realm. No page or physical pointer events drive it.
function cursor({x, y, from, duration = 0, label = "AI", click, hide, rect, highlightOnly}, expected) {
  const key = Symbol.for("browser-mcp.cursor");
  let state = globalThis[key];
  if (hide) {
    state?.remove();
    return true;
  }
  if (location.href.split("#")[0] !== expected.split("#")[0] || window !== window.top)
    throw Error();

  if (!state?.host.isConnected) {
    state?.remove();
    const host = document.createElement("div");
    host.setAttribute("data-browser-mcp-cursor", "");
    host.setAttribute("aria-hidden", "true");
    host.inert = true;
    host.style.cssText = "all:initial!important;position:fixed!important;left:0!important;top:0!important;" +
      "width:0!important;height:0!important;display:block!important;overflow:visible!important;" +
      "pointer-events:none!important;z-index:2147483647!important";
    const root = host.attachShadow({mode: "closed"});
    const layer = (parent, css) => {
      const el = document.createElement("div");
      el.style.cssText = "position:absolute;pointer-events:none;" + css;
      parent.append(el);
      return el;
    };
    const box = layer(root, "left:0;top:0;width:0;height:0;border-radius:6px;" +
      "border:2px solid #f96f61;background:rgba(249,111,97,0.12);" +
      "box-shadow:0 0 0 1px rgba(255,255,255,0.65);opacity:0;box-sizing:border-box");
    const marker = layer(root, "transform-origin:0 0;will-change:transform");
    const ring = layer(marker, "left:-16px;top:-16px;width:28px;height:28px;border-radius:50%;" +
      "border:2px solid #f96f61;box-shadow:0 0 0 1px white;opacity:0");
    const arrow = document.createElement("canvas");
    const scale = Math.min(3, Math.max(1, devicePixelRatio));
    arrow.width = arrow.height = Math.round(42 * scale);
    arrow.style.cssText = "position:absolute;left:-6px;top:-6px;width:42px;height:42px;" +
      "pointer-events:none;filter:drop-shadow(0 2px 3px #261e3759)";
    const ctx = arrow.getContext("2d");
    ctx.scale(scale, scale);
    const gradient = ctx.createLinearGradient(6, 6, 29, 34);
    gradient.addColorStop(0, "#ffad87");
    gradient.addColorStop(0.6, "#f96f61");
    gradient.addColorStop(1, "#db413a");
    const path = new Path2D("M6 6 Q5 4 8 5 L33 16 Q36 18 33 19 L22 22 L18 33 Q17 36 15 33 Z");
    ctx.fillStyle = gradient;
    ctx.strokeStyle = "#261e37";
    ctx.lineWidth = 2.3;
    ctx.lineJoin = "round";
    ctx.fill(path);
    ctx.stroke(path);
    marker.append(arrow);
    const badge = layer(marker, "display:flex;align-items:center;gap:4px;white-space:nowrap;" +
      "background:linear-gradient(120deg,#ff9a7c,#f96f61);color:#261e37;border:1.5px solid #261e37;" +
      "font:700 12px/18px system-ui,sans-serif;letter-spacing:.3px;border-radius:12px;" +
      "padding:1px 8px;box-shadow:0 2px 6px #261e3745");
    const star = document.createElement("span");
    star.textContent = "✦";
    star.style.color = "#261e37";
    const text = document.createTextNode("");
    badge.append(star, text);
    document.documentElement.append(host);
    state = globalThis[key] = {host, box, marker, ring, arrow, badge, text, remove() {
      clearTimeout(this.timer);
      host.remove();
      if (globalThis[key] === this) delete globalThis[key];
    }};
  }
  clearTimeout(state.timer);
  state.timer = setTimeout(() => state.remove(), 6000);
  const {box, marker, badge, ring, arrow, text} = state;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (rect && rect.width > 0 && rect.height > 0) {
    box.style.left = (rect.x - 2) + "px";
    box.style.top = (rect.y - 2) + "px";
    box.style.width = (rect.width + 4) + "px";
    box.style.height = (rect.height + 4) + "px";
    box.getAnimations().forEach(a => a.cancel());
    if (reduced) {
      box.style.opacity = "0.85";
    } else {
      box.animate([
        {opacity: 0, transform: "scale(0.98)"},
        {opacity: 1, transform: "scale(1)", offset: 0.15},
        {opacity: 0, transform: "scale(1)"}
      ], {duration: 600, easing: "ease-out"});
    }
  }
  if (highlightOnly) {
    if (!marker.style.transform) marker.style.display = "none";
    return true;
  }
  marker.style.display = "";
  text.data = Array.from(label || "AI").slice(0, 16).join("");
  const flipX = x + 23 + badge.offsetWidth > innerWidth;
  const flipY = y + 48 > innerHeight;
  badge.style.left = (flipX ? -badge.offsetWidth - 20 : 20) + "px";
  badge.style.top = flipY ? "-43px" : "20px";
  arrow.style.transformOrigin = "6px 6px";
  arrow.style.transform = "scale(" + (flipX ? -1 : 1) + "," + (flipY ? -1 : 1) + ")";
  const at = (x, y) => "translate3d(" + x + "px," + y + "px,0)";
  const start = from ? at(...from) : marker.style.transform;
  marker.getAnimations().forEach(animation => animation.cancel());
  marker.style.transform = at(x, y);
  if (duration && start) {
    marker.animate([{transform:start}, {transform:at(x,y)}], {
      duration, easing: from ? "cubic-bezier(.3333,0,.6667,1)" : "linear"
    });
  }
  if (click && !reduced) {
    ring.animate([{opacity:1, transform:"scale(.25)"}, {opacity:0, transform:"scale(1.6)"}],
                 {duration:420, easing:"ease-out"});
  }
  return true;
}
