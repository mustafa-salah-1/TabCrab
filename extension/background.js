// Group only the sender tab. A page marker is a visual hint, never an access grant.
const DEFAULTS = {
  title: "AI working now",
  color: "red",
  ttlMs: 60000,
  paused: false
};
const VALID_COLORS = new Set([
  "grey", "blue", "red", "yellow", "green", "pink", "purple", "cyan", "orange"
]);
const AGENT_COLORS = new Map([
  ["Codex", "blue"], ["Claude", "orange"], ["Antigravity", "purple"], ["OpenCode", "green"]
]);
const NAV_GRACE_MS = 3500;

const key = id => "marker:" + id;
const store = chrome.storage.session;
let pending = Promise.resolve();

function enqueue(operation) {
  // A change on one tab can affect the colors on every tab.
  pending = pending.then(operation).then(syncGroups)
    .catch(() => console.warn("Tab label unavailable or tab closed"));
  return pending;
}

async function getSettings() {
  const raw = (await chrome.storage.local.get("settings")).settings || {};
  const title = String(raw.title || DEFAULTS.title).trim().slice(0, 32) || DEFAULTS.title;
  const color = VALID_COLORS.has(raw.color) ? raw.color : DEFAULTS.color;
  const ttlMs = [15000, 60000, 180000].includes(Number(raw.ttlMs))
    ? Number(raw.ttlMs)
    : DEFAULTS.ttlMs;
  const paused = Boolean(raw.paused);
  return { title, color, ttlMs, paused };
}

async function refreshBadge() {
  try {
    const settings = await getSettings();
    const all = await store.get(null);
    const count = Object.keys(all).filter(k => k.startsWith("marker:")).length;
    if (settings.paused) {
      await chrome.action.setBadgeText({ text: "II" });
      await chrome.action.setBadgeBackgroundColor({ color: "#6b7280" });
    } else if (count > 0) {
      await chrome.action.setBadgeText({ text: String(count) });
      await chrome.action.setBadgeBackgroundColor({ color: "#f96f61" });
    } else {
      await chrome.action.setBadgeText({ text: "" });
    }
    if (chrome.action.setBadgeTextColor) {
      await chrome.action.setBadgeTextColor({ color: "#ffffff" });
    }
  } catch {
    // Ignore badge update failures when browser action is unavailable.
  }
}

async function forget(id) {
  await store.remove(key(id));
  await chrome.alarms.clear(key(id));
  await chrome.alarms.clear("nav:" + id);
}

async function owns(tab, saved) {
  if (tab.pinned || tab.groupId !== saved.group) return false;
  const group = await chrome.tabGroups.get(saved.group).catch(() => null);
  if (!group) return false;
  if (group.title !== saved.title || group.color !== saved.color || group.shared) return false;
  const members = await chrome.tabs.query({ groupId: saved.group });
  return members.length === 1 && members[0].id === tab.id;
}

async function update(id, active, expired = false, agentName = null) {
  const saved = (await store.get(key(id)))[key(id)];
  if (expired && (!saved || saved.until > Date.now())) return;
  if (!active && !saved) return;
  const tab = await chrome.tabs.get(id).catch(() => null);
  if (!tab || (saved && !(await owns(tab, saved)))) {
    // The user took over this group or moved the tab.
    await forget(id);
    return;
  }
  const settings = await getSettings();
  if (!active || settings.paused) {
    if (saved) {
      await chrome.tabs.ungroup(id);
      await forget(id);
    }
    return;
  }
  let group = saved?.group;
  const title = agentName || settings.title;
  const color = saved?.color || settings.color;
  if (!saved) {
    if (tab.pinned || tab.groupId !== -1) return;
    group = await chrome.tabs.group({ tabIds: [id], createProperties: { windowId: tab.windowId } });
    try {
      await chrome.tabGroups.update(group, { title, color });
    } catch (error) {
      if ((await chrome.tabs.get(id)).groupId === group) await chrome.tabs.ungroup(id);
      throw error;
    }
  } else if (saved.title !== title) {
    await chrome.tabGroups.update(group, { title, color });
  }
  const until = Date.now() + settings.ttlMs;
  await store.set({ [key(id)]: { group, until, title, color, agentName, navExpireAt: null } });
  await chrome.alarms.clear("nav:" + id);
  await chrome.alarms.create(key(id), { when: until });
}

async function startNavGrace(id) {
  const saved = (await store.get(key(id)))[key(id)];
  if (!saved) return;
  const navExpireAt = Date.now() + NAV_GRACE_MS;
  await store.set({ [key(id)]: { ...saved, navExpireAt } });
  await chrome.alarms.create("nav:" + id, { when: navExpireAt });
  setTimeout(() => enqueue(() => expireNavGrace(id)), NAV_GRACE_MS + 50);
}

async function expireNavGrace(id) {
  const saved = (await store.get(key(id)))[key(id)];
  if (!saved?.navExpireAt || saved.navExpireAt > Date.now()) return;
  await update(id, false);
}

async function syncGroups() {
  const settings = await getSettings();
  const all = await store.get(null);
  const active = [];
  for (const [entry, saved] of Object.entries(all)) {
    if (!entry.startsWith("marker:")) continue;
    const id = Number(entry.slice(7));
    const tab = await chrome.tabs.get(id).catch(() => null);
    if (!tab || !(await owns(tab, saved))) {
      await forget(id);
      continue;
    }
    if (settings.paused || saved.until <= Date.now()) {
      await chrome.tabs.ungroup(id);
      await forget(id);
      continue;
    }
    active.push([id, saved]);
  }
  const agents = new Set(active.map(([, saved]) => saved.agentName).filter(name => AGENT_COLORS.has(name)));
  for (const [id, saved] of active) {
    const title = saved.agentName || settings.title;
    const agentColor = agents.size > 1 ? AGENT_COLORS.get(saved.agentName) : undefined;
    const color = agentColor || settings.color;
    if (saved.title !== title || saved.color !== color) {
      await chrome.tabGroups.update(saved.group, { title, color });
      await store.set({ [key(id)]: { ...saved, title, color } });
    }
  }
  await refreshBadge();
}

async function clearAll() {
  const all = await store.get(null);
  const ids = Object.keys(all)
    .filter(k => k.startsWith("marker:"))
    .map(k => Number(k.slice(7)));
  for (const id of ids) await update(id, false);
}

chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== chrome.runtime.id) return;
  if (!sender.tab && message?.type) {
    if (message.type === "clearAll") {
      enqueue(clearAll).then(() => reply(true));
      return true;
    }
    if (message.type === "ungroup" && Number.isInteger(message.tabId)) {
      enqueue(() => update(message.tabId, false)).then(() => reply(true));
      return true;
    }
    if (message.type === "applySettings") {
      enqueue().then(() => reply(true));
      return true;
    }
    return;
  }
  const id = sender.tab?.id;
  if (sender.frameId !== 0 || !Number.isInteger(id) || typeof message?.active !== "boolean") return;
  const agentName = AGENT_COLORS.has(message.agentName) ? message.agentName : null;
  enqueue(() => update(id, message.active, false, agentName)).then(() => reply(true));
  return true;
});

chrome.alarms.onAlarm.addListener(alarm => {
  if (alarm.name.startsWith("marker:")) {
    const id = Number(alarm.name.slice(7));
    enqueue(() => update(id, false, true));
  } else if (alarm.name.startsWith("nav:")) {
    const id = Number(alarm.name.slice(4));
    enqueue(() => expireNavGrace(id));
  }
});

chrome.tabs.onRemoved.addListener(id => enqueue(() => forget(id)));
chrome.tabs.onUpdated.addListener((id, change) => {
  if (change.status === "loading") enqueue(() => startNavGrace(id));
});
chrome.runtime.onStartup.addListener(() => enqueue());
chrome.runtime.onInstalled.addListener(() => enqueue());
enqueue();
