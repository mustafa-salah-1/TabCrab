const DEFAULTS = {
  title: "AI working now",
  color: "red",
  ttlMs: 60000,
  paused: false
};

const COLOR_HEX = {
  red: "#f28b82",
  orange: "#fcad70",
  yellow: "#fdd663",
  green: "#81c995",
  cyan: "#78d9ec",
  blue: "#8ab4f8",
  purple: "#c58af9",
  pink: "#ff8bcb",
  grey: "#9aa0a6"
};

const statusPill = document.getElementById("status-pill");
const pauseBtn = document.getElementById("pause-btn");
const clearBtn = document.getElementById("clear-btn");
const tabList = document.getElementById("tab-list");
const labelInput = document.getElementById("label-input");
const swatchesEl = document.getElementById("color-swatches");
const ttlSelect = document.getElementById("ttl-select");

let currentSettings = { ...DEFAULTS };

async function loadSettings() {
  const raw = (await chrome.storage.local.get("settings")).settings || {};
  currentSettings = {
    title: String(raw.title || DEFAULTS.title).trim().slice(0, 32) || DEFAULTS.title,
    color: COLOR_HEX[raw.color] ? raw.color : DEFAULTS.color,
    ttlMs: [15000, 60000, 180000].includes(Number(raw.ttlMs)) ? Number(raw.ttlMs) : DEFAULTS.ttlMs,
    paused: Boolean(raw.paused)
  };
  labelInput.value = currentSettings.title;
  ttlSelect.value = String(currentSettings.ttlMs);
  pauseBtn.textContent = currentSettings.paused ? "Resume Labels" : "Pause Labels";
  pauseBtn.classList.toggle("primary", currentSettings.paused);
  renderSwatches();
}

async function saveSettings(patch) {
  currentSettings = { ...currentSettings, ...patch };
  await chrome.storage.local.set({ settings: currentSettings });
  await chrome.runtime.sendMessage({ type: "applySettings" }).catch(() => {});
  await refreshState();
}

function renderSwatches() {
  swatchesEl.replaceChildren();
  for (const [name, hex] of Object.entries(COLOR_HEX)) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "swatch" + (currentSettings.color === name ? " selected" : "");
    btn.style.background = hex;
    btn.title = name;
    btn.setAttribute("aria-label", name);
    btn.addEventListener("click", () => saveSettings({ color: name }));
    swatchesEl.append(btn);
  }
}

async function renderTabs() {
  const all = await chrome.storage.session.get(null);
  const entries = Object.entries(all)
    .filter(([k]) => k.startsWith("marker:"))
    .map(([k, v]) => ({ id: Number(k.slice(7)), ...v }));

  const resolved = [];
  for (const entry of entries) {
    try {
      const tab = await chrome.tabs.get(entry.id);
      resolved.push({ entry, tab });
    } catch {
      // Tab may have closed concurrently.
    }
  }

  clearBtn.disabled = resolved.length === 0;
  const activeCount = resolved.filter(({entry}) => entry.until > Date.now()).length;
  if (currentSettings.paused) {
    statusPill.textContent = "Paused";
    statusPill.classList.remove("active");
  } else if (activeCount > 0) {
    statusPill.textContent = `${activeCount} active`;
    statusPill.classList.add("active");
  } else {
    statusPill.textContent = "Idle";
    statusPill.classList.remove("active");
  }

  tabList.replaceChildren();
  if (resolved.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = currentSettings.paused
      ? "Tab labels are paused."
      : "No tabs currently marked by AI.";
    tabList.append(empty);
    return;
  }

  resolved.sort((a, b) => a.tab.index - b.tab.index);
  for (const { entry, tab } of resolved) {
    const row = document.createElement("div");
    row.className = "tab-item";

    const meta = document.createElement("div");
    meta.className = "tab-meta";

    const dot = document.createElement("span");
    dot.className = "dot";
    dot.style.background = COLOR_HEX[entry.color] || COLOR_HEX.red;

    const info = document.createElement("div");
    const name = document.createElement("div");
    name.className = "tab-name";
    name.textContent = `Tab #${tab.index + 1}` + (tab.active ? " (current)" : "");

    const sub = document.createElement("div");
    sub.className = "tab-sub";
    const secs = Math.max(0, Math.ceil((entry.until - Date.now()) / 1000));
    sub.textContent = `${entry.title || DEFAULTS.title} · ${secs ? secs + "s left" : "idle"}`;

    info.append(name, sub);
    meta.append(dot, info);

    const actions = document.createElement("div");
    actions.className = "tab-actions";

    const focusBtn = document.createElement("button");
    focusBtn.type = "button";
    focusBtn.textContent = "Focus";
    focusBtn.addEventListener("click", async () => {
      await chrome.tabs.update(tab.id, { active: true });
      await chrome.windows.update(tab.windowId, { focused: true });
    });

    const ungroupBtn = document.createElement("button");
    ungroupBtn.type = "button";
    ungroupBtn.textContent = "Ungroup";
    ungroupBtn.addEventListener("click", async () => {
      await chrome.runtime.sendMessage({ type: "ungroup", tabId: tab.id }).catch(() => {});
      await renderTabs();
    });

    actions.append(focusBtn, ungroupBtn);
    row.append(meta, actions);
    tabList.append(row);
  }
}

async function refreshState() {
  await loadSettings();
  await renderTabs();
}

pauseBtn.addEventListener("click", () => {
  saveSettings({ paused: !currentSettings.paused });
});

clearBtn.addEventListener("click", async () => {
  await chrome.runtime.sendMessage({ type: "clearAll" }).catch(() => {});
  await renderTabs();
});

let labelTimer;
labelInput.addEventListener("input", () => {
  clearTimeout(labelTimer);
  labelTimer = setTimeout(() => {
    const title = labelInput.value.trim().slice(0, 32) || DEFAULTS.title;
    saveSettings({ title });
  }, 250);
});

ttlSelect.addEventListener("change", () => {
  saveSettings({ ttlMs: Number(ttlSelect.value) });
});

refreshState();
setInterval(renderTabs, 1000);
