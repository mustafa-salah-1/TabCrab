// Group only the sender tab. A page marker is a visual hint, never an access grant.
const title = "AI working now";
const color = "purple";
const key = id => "marker:" + id;
const store = chrome.storage.session;
const pending = new Map();

function enqueue(id, operation) {
  const task = (pending.get(id) || Promise.resolve()).then(operation)
    .catch(() => console.warn("Tab label unavailable or tab closed"));
  pending.set(id, task);
  task.finally(() => { if (pending.get(id) === task) pending.delete(id); });
  return task;
}

async function forget(id) {
  await store.remove(key(id));
  await chrome.alarms.clear(key(id));
}

async function owns(tab, saved) {
  if (tab.pinned || tab.groupId !== saved.group) return false;
  const group = await chrome.tabGroups.get(saved.group);
  if (group.title !== title || group.color !== color || group.shared) return false;
  const members = await chrome.tabs.query({groupId: saved.group});
  return members.length === 1 && members[0].id === tab.id;
}

async function update(id, active, expired = false) {
  const saved = (await store.get(key(id)))[key(id)];
  if (expired && (!saved || saved.until > Date.now())) return;
  if (!active && !saved) return;
  const tab = await chrome.tabs.get(id);
  if (saved && !(await owns(tab, saved))) {
    // The user took over this group or moved the tab.
    await forget(id);
    return;
  }
  if (!active) {
    if (saved) {
      await chrome.tabs.ungroup(id);
      await forget(id);
    }
    return;
  }
  let group = saved?.group;
  if (!saved) {
    if (tab.pinned || tab.groupId !== -1) return;
    group = await chrome.tabs.group({tabIds: [id], createProperties: {windowId: tab.windowId}});
    try {
      await chrome.tabGroups.update(group, {title, color});
    } catch (error) {
      if ((await chrome.tabs.get(id)).groupId === group) await chrome.tabs.ungroup(id);
      throw error;
    }
  }
  const until = Date.now() + 60000;
  await store.set({[key(id)]: {group, until}});
  await chrome.alarms.create(key(id), {when: until});
}

chrome.runtime.onMessage.addListener((message, sender, reply) => {
  const id = sender.tab?.id;
  if (sender.id !== chrome.runtime.id || sender.frameId !== 0 ||
      !Number.isInteger(id) || typeof message?.active !== "boolean") return;
  enqueue(id, () => update(id, message.active)).then(() => reply(true));
  return true;
});
chrome.alarms.onAlarm.addListener(alarm => {
  if (!alarm.name.startsWith("marker:")) return;
  const id = Number(alarm.name.slice(7));
  enqueue(id, () => update(id, false, true));
});
chrome.tabs.onRemoved.addListener(id => enqueue(id, () => forget(id)));
chrome.tabs.onUpdated.addListener((id, change) => {
  if (change.status === "loading") enqueue(id, () => update(id, false));
});
