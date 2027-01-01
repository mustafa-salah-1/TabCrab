// Called in an isolated realm. Only the server supplies pointer and verify.
async function motion({args: a, pointer, verify, byUid}, expected) {
  const check = () => {
    if (location.href.split("#")[0] !== expected.split("#")[0]) throw Error();
  };
  check();
  const targeted = byUid || a.selector;
  const element = byUid ? this : a.selector ? document.querySelector(a.selector) : document.scrollingElement;
  if (!element?.isConnected || (pointer && window !== window.top)) throw Error();
  const animate = () => !document.hidden && !matchMedia("(prefers-reduced-motion: reduce)").matches;
  // A tab can become hidden between frames. Never leave the call waiting on a paused RAF.
  const frame = () => new Promise(resolve => {
    const id = requestAnimationFrame(() => { clearTimeout(timer); resolve(); });
    const timer = setTimeout(() => { cancelAnimationFrame(id); resolve(); }, 120);
  });

  if (targeted && !(a.direction && a.scrollContainer)) {
    const rect = element.getBoundingClientRect();
    const cx = rect.x + rect.width / 2, cy = rect.y + rect.height / 2;
    if (!verify && (!pointer || !element.contains(document.elementFromPoint(cx, cy)))) {
      // Let the browser handle nested scrollers, writing modes and scroll margins.
      const smooth = animate();
      element.scrollIntoView({block: "center", inline: pointer ? "center" : "nearest",
                              behavior: smooth ? "smooth" : "instant"});
      if (smooth) {
        const start = performance.now();
        let prev = rect, stable = 0;
        while (performance.now() - start < 1800) {
          await frame();
          check();
          const box = element.getBoundingClientRect();
          stable = box.x === prev.x && box.y === prev.y ? stable + 1 : 0;
          prev = box;
          if (stable >= 3 && performance.now() - start >= 90) break;
        }
      }
    }
  } else if (!pointer) {
    const x = element.scrollLeft, y = element.scrollTop;
    const n = a.amount ?? 600;
    const dx = a.direction === "left" ? -n : a.direction === "right" ? n : 0;
    const dy = ({up: -n, down: n, left: 0, right: 0, top: -element.scrollHeight,
                 bottom: element.scrollHeight})[a.direction || "down"];
    const range = element.scrollHeight - element.clientHeight;
    // Clamp long moves to the available range so easing continues to the edge.
    const bound = (delta, pos, max, reversed) => Math.max(reversed ? -max : 0,
      Math.min(reversed ? 0 : max, pos + delta)) - pos;
    const style = getComputedStyle(element);
    const mx = bound(dx, x, element.scrollWidth - element.clientWidth, style.direction === "rtl");
    const my = bound(dy, y, range, style.flexDirection === "column-reverse");
    const distance = Math.hypot(mx, my);
    if (animate() && distance > 1) {
      const duration = Math.min(850, 180 + Math.sqrt(distance) * 15);
      const start = performance.now();
      while (true) {
        await frame();
        check();
        const t = (performance.now() - start) / duration;
        if (t >= 1 || !animate()) break;
        const eased = t * t * (3 - 2 * t);
        element.scrollTo({left: x + mx * eased, top: y + my * eased, behavior: "instant"});
      }
    }
    element.scrollTo({left: x + dx, top: y + dy, behavior: "instant"});
  }

  if (!pointer) return {x: element.scrollLeft, y: element.scrollTop, windowX: scrollX, windowY: scrollY};
  let {x, y} = a;
  let rect = null;
  if (targeted) {
    const box = element.getBoundingClientRect();
    x = box.x + box.width / 2;
    y = box.y + box.height / 2;
    rect = {
      x: Math.round(box.x),
      y: Math.round(box.y),
      width: Math.round(box.width),
      height: Math.round(box.height)
    };
  }
  if (!Number.isFinite(x) || !Number.isFinite(y)) throw Error();
  x = Math.floor(x); y = Math.floor(y);
  const hit = document.elementFromPoint(x, y);
  if (!hit || (targeted && !element.contains(hit)) ||
      hit.closest('iframe,input[type=password],input[type=file]')) throw Error();
  return {x, y, rect, smooth: animate(), width: innerWidth, height: innerHeight};
}
