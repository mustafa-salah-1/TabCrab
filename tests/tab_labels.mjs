// Run with node --test tests/tab_labels.mjs. No browser profile required.
import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const worker = readFileSync(new URL("../extension/background.js", import.meta.url), "utf8");

function setup(count = 2) {
  const tabs = Array.from({length: count}, (_, i) => ({id: i + 1, groupId: -1, windowId: 1}));
  const groups = new Map();
  const saved = {};
  const settings = {};
  const event = () => ({addListener(fn) { this.fire = fn; }});
  const get = id => tabs.find(tab => tab.id === id);
  let next = 10;
  const chrome = {
    runtime: {id: "test", onMessage: event(), onStartup: event(), onInstalled: event()},
    action: {setBadgeText() {}, setBadgeBackgroundColor() {}},
    storage: {local: {get: () => ({settings})}, session: {
      get: () => saved,
      set: data => Object.assign(saved, data),
      remove: key => delete saved[key]
    }},
    tabs: {
      get: async id => get(id), onRemoved: event(), onUpdated: event(),
      query: ({groupId}) => tabs.filter(t => t.groupId === groupId),
      group: ({tabIds, groupId}) => get(tabIds[0]).groupId = groupId ?? ++next,
      ungroup: ids => [ids].flat().forEach(id => get(id).groupId = -1)
    },
    tabGroups: {
      get: async id => groups.get(id),
      update: (id, data) => groups.set(id, {...data, id, windowId: tabs.find(tab => tab.groupId === id).windowId})
    },
    alarms: {create() {}, clear() {}, onAlarm: event()}
  };
  runInNewContext(worker, {chrome, console});
  const mark = (id, active, agentName, chatScope) => new Promise(resolve => {
    chrome.runtime.onMessage.fire({active, agentName, chatScope}, {tab: get(id), id: "test", frameId: 0}, resolve);
  });
  const applySettings = changes => new Promise(resolve => {
    Object.assign(settings, changes);
    chrome.runtime.onMessage.fire({type: "applySettings"}, {id: "test"}, resolve);
  });
  const ungroup = tabId => new Promise(resolve => {
    chrome.runtime.onMessage.fire({type: "ungroup", tabId}, {id: "test"}, resolve);
  });
  return {tabs, groups, mark, applySettings, ungroup};
}

test("each marker gets one group and removal is local", async () => {
  const {tabs, groups, mark} = setup();
  await Promise.all([mark(1, true), mark(1, true), mark(2, true)]);
  assert.equal(groups.size, 2);
  assert.equal(groups.get(tabs[0].groupId).title, "AI working now");
  assert.equal(groups.get(tabs[0].groupId).color, "red");
  await mark(1, false);
  assert.equal(tabs[0].groupId, -1);
  assert.notEqual(tabs[1].groupId, -1);
});

test("existing groups and pinned tabs stay untouched", async () => {
  const {tabs, groups, mark} = setup();
  tabs[0].pinned = true;
  tabs[1].groupId = 42;
  for (const id of [1, 2]) {
    await mark(id, true);
    await mark(id, false);
  }
  assert.equal(groups.size, 0);
  assert.equal(tabs[1].groupId, 42);
});

test("user-owned groups survive cleanup", async () => {
  for (const change of ["title", "color", "member"]) {
    const {tabs, groups, mark} = setup();
    await mark(1, true);
    const group = tabs[0].groupId;
    if (change === "member") tabs[1].groupId = group;
    else groups.get(group)[change] = "custom";
    await mark(1, false);
    assert.equal(tabs[0].groupId, group);
  }
});

test("supported clients label tabs independently and follow the latest activity", async () => {
  const {tabs, groups, mark, applySettings} = setup();
  await Promise.all([mark(1, true, "Codex"), mark(2, true, "Claude")]);
  const first = tabs[0].groupId;
  const second = tabs[1].groupId;
  assert.equal(groups.get(first).title, "Codex");
  assert.equal(groups.get(second).title, "Claude");
  assert.equal(groups.get(first).color, "blue");
  assert.equal(groups.get(second).color, "orange");

  await applySettings({title: "Working", color: "pink"});
  assert.equal(groups.get(first).title, "Codex");
  assert.equal(groups.get(second).title, "Claude");
  assert.equal(groups.get(first).color, "blue");
  assert.equal(groups.get(second).color, "orange");

  await mark(1, true, "Antigravity");
  await mark(2, true, "OpenCode");
  assert.equal(tabs[0].groupId, first);
  assert.equal(tabs[1].groupId, second);
  assert.equal(groups.get(first).title, "Antigravity");
  assert.equal(groups.get(second).title, "OpenCode");
  assert.equal(groups.get(first).color, "purple");
  assert.equal(groups.get(second).color, "green");

  await mark(1, true, "Unknown");
  assert.equal(groups.get(first).title, "Working");
  assert.equal(groups.get(first).color, "pink");
  assert.equal(groups.get(second).color, "pink");
  await applySettings({title: "Active"});
  assert.equal(groups.get(first).title, "Active");
  assert.equal(groups.get(second).title, "OpenCode");
});

test("client colors appear only while multiple distinct clients own groups", async () => {
  const {tabs, groups, mark, applySettings} = setup();
  await applySettings({color: "cyan"});
  await mark(1, true, "Codex");
  await mark(2, true, "Codex");
  const first = tabs[0].groupId;
  const second = tabs[1].groupId;
  assert.equal(groups.get(first).color, "cyan");
  assert.equal(groups.get(second).color, "cyan");

  await mark(2, true, "Claude");
  assert.equal(groups.get(first).color, "blue");
  assert.equal(groups.get(second).color, "orange");
  await mark(2, false);
  assert.equal(groups.get(first).color, "cyan");
  assert.equal(tabs[1].groupId, -1);
});

test("a chat reuses its group across tabs and idle periods", async () => {
  const {tabs, groups, mark, ungroup} = setup(3);
  const firstChat = "0000000000000001";
  const secondChat = "0000000000000002";
  await mark(1, true, "Codex", firstChat);
  const firstGroup = tabs[0].groupId;
  await mark(1, false, "Codex", firstChat);
  await mark(1, true, "Codex", firstChat);
  await mark(2, true, "Codex", firstChat);
  assert.equal(tabs[0].groupId, firstGroup);
  assert.equal(tabs[1].groupId, firstGroup);
  assert.equal(groups.size, 1);

  await mark(3, true, "Codex", secondChat);
  const secondGroup = tabs[2].groupId;
  assert.notEqual(secondGroup, firstGroup);
  await mark(2, true, "Codex", secondChat);
  await mark(2, false, "Codex", firstChat);
  assert.equal(tabs[1].groupId, secondGroup);
  assert.equal(tabs[0].groupId, firstGroup);
  await ungroup(2);
  assert.equal(tabs[1].groupId, -1);
  assert.equal(tabs[2].groupId, secondGroup);
});

test("chat groups are window-specific and respect manually added tabs", async () => {
  const {tabs, groups, mark} = setup(4);
  const chat = "0000000000000001";
  tabs[3].windowId = 2;
  await mark(1, true, "Codex", chat);
  await mark(2, true, "Codex", chat);
  await mark(4, true, "Codex", chat);
  const group = tabs[0].groupId;
  assert.equal(tabs[1].groupId, group);
  assert.notEqual(tabs[3].groupId, group);
  tabs[2].groupId = group;
  await mark(1, false, "Codex", chat);
  assert.equal(tabs[0].groupId, group);
  assert.equal(tabs[2].groupId, group);
  assert.equal(groups.size, 2);
});
