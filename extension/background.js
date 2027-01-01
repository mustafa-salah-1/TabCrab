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
    const count = Object.entries(all)
      .filter(([k, saved]) => k.startsWith("marker:") && saved.until > Date.now()).length;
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

async function managedGroups() {
  const all = await store.get(null);
  const records = new Map();
  for (const [entry, saved] of Object.entries(all)) {
    if (!entry.startsWith("marker:")) continue;
    if (!records.has(saved.group)) records.set(saved.group, new Map());
    records.get(saved.group).set(Number(entry.slice(7)), saved);
  }

  const managed = [];
  for (const [groupId, entries] of records) {
    const group = await chrome.tabGroups.get(groupId).catch(() => null);
    const members = group ? await chrome.tabs.query({ groupId }) : [];
    const saved = entries.get(members[0]?.id);
    // A renamed, recolored, shared, or manually expanded group belongs to the user.
    if (saved && !group.shared && group.title === saved.title && group.color === saved.color
        && members.every(tab => !tab.pinned && entries.has(tab.id))) {
      const tabIds = new Set(members.map(tab => tab.id));
      managed.push({ group, saved, entries, tabIds });
      for (const id of entries.keys()) {
        if (!tabIds.has(id)) await forget(id);
      }
    } else {
      for (const id of entries.keys()) await forget(id);
    }
  }
  return managed;
}

async function update(id, active, { expired = false, agentName = null, chatScope = null } = {}) {
  const saved = (await store.get(key(id)))[key(id)];
  if (expired && (!saved?.until || saved.until > Date.now())) return;
  if (!active && (!saved || (chatScope && chatScope !== saved.chatScope))) return;
  const tab = await chrome.tabs.get(id).catch(() => null);
  if (!tab) {
    await forget(id);
    return;
  }
  const managed = await managedGroups();
  const current = managed.find(entry => entry.tabIds.has(id));
  if (saved && !current) return;
  const settings = await getSettings();
  if (!active || settings.paused) {
    if (current && (settings.paused || !saved.chatScope)) {
      await chrome.tabs.ungroup(id);
      await forget(id);
    } else if (current && saved.until) {
      await store.set({ [key(id)]: { ...saved, until: 0, navExpireAt: null } });
      await chrome.alarms.clear(key(id));
      await chrome.alarms.clear("nav:" + id);
    }
    return;
  }
  if (tab.pinned || (!current && tab.groupId !== -1)) return;
  chatScope ||= current?.saved.chatScope;
  const destination = chatScope ? managed.find(entry =>
    entry.group.windowId === tab.windowId && entry.saved.chatScope === chatScope
  ) : current;
  let group = destination?.group.id;
  const title = agentName || settings.title;
  const color = destination?.saved.color || settings.color;
  if (!destination) {
    group = await chrome.tabs.group({ tabIds: [id], createProperties: { windowId: tab.windowId } });
    try {
      await chrome.tabGroups.update(group, { title, color });
    } catch (error) {
      if ((await chrome.tabs.get(id)).groupId === group) await chrome.tabs.ungroup(id);
      throw error;
    }
  } else if (current !== destination) {
    await chrome.tabs.group({ tabIds: [id], groupId: group });
  }
  const until = Date.now() + settings.ttlMs;
  await store.set({
    [key(id)]: { group, until, title: destination?.saved.title || title, color, agentName, chatScope, navExpireAt: null }
  });
  await chrome.alarms.clear("nav:" + id);
  await chrome.alarms.create(key(id), { when: until });
}

async function startNavGrace(id) {
  const saved = (await store.get(key(id)))[key(id)];
  if (!saved?.until) return;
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
  const managed = await managedGroups();
  const now = Date.now();
  const active = ({ entries, tabIds }) => [...tabIds].some(id => entries.get(id).until > now);
  const agents = new Set(managed.filter(active)
    .map(({ saved }) => saved.agentName).filter(name => AGENT_COLORS.has(name)));
  for (const entry of managed) {
    const { group, saved, entries, tabIds } = entry;
    if (settings.paused || (!saved.chatScope && !active(entry))) {
      await chrome.tabs.ungroup([...tabIds]);
      for (const id of tabIds) await forget(id);
    } else {
      const title = saved.agentName || settings.title;
      const agentColor = agents.size > 1 && active(entry) ? AGENT_COLORS.get(saved.agentName) : undefined;
      const color = agentColor || settings.color;
      if (group.title !== title || group.color !== color) {
        await chrome.tabGroups.update(group.id, { title, color });
        await store.set(Object.fromEntries([...tabIds].map(id => [key(id), { ...entries.get(id), title, color }])));
      }
    }
  }
  await refreshBadge();
}

async function ungroup(id) {
  for (const { tabIds } of await managedGroups()) {
    const ids = id === undefined ? [...tabIds] : tabIds.has(id) ? [id] : [];
    if (!ids.length) continue;
    await chrome.tabs.ungroup(ids);
    for (const tabId of ids) await forget(tabId);
  }
}

chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== chrome.runtime.id) return;
  if (!sender.tab && message?.type) {
    if (message.type === "clearAll") {
      enqueue(() => ungroup()).then(() => reply(true));
      return true;
    }
    if (message.type === "ungroup" && Number.isInteger(message.tabId)) {
      enqueue(() => ungroup(message.tabId)).then(() => reply(true));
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
  const chatScope = typeof message.chatScope === "string" && /^[0-9a-f]{16}$/.test(message.chatScope)
    ? message.chatScope : null;
  enqueue(() => update(id, message.active, { agentName, chatScope })).then(() => reply(true));
  return true;
});

chrome.alarms.onAlarm.addListener(alarm => {
  if (alarm.name.startsWith("marker:")) {
    const id = Number(alarm.name.slice(7));
    enqueue(() => update(id, false, { expired: true }));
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
