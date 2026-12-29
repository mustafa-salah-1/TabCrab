// Run with node --test tests/tab_labels.mjs. No browser profile required.
import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const worker = readFileSync(new URL("../extension/background.js", import.meta.url), "utf8");

function setup() {
  const tabs = [{id: 1, groupId: -1}, {id: 2, groupId: -1}];
  const groups = new Map();
  const saved = {};
  const event = () => ({addListener(fn) { this.fire = fn; }});
  const get = id => tabs.find(tab => tab.id === id);
  let next = 10;
  const chrome = {
    runtime: {id: "test", onMessage: event()},
    storage: {session: {
      get: () => saved,
      set: data => Object.assign(saved, data),
      remove: key => delete saved[key]
    }},
    tabs: {
      get, onRemoved: event(), onUpdated: event(),
      query: ({groupId}) => tabs.filter(t => t.groupId === groupId),
      group: ({tabIds}) => get(tabIds[0]).groupId = ++next,
      ungroup: id => get(id).groupId = -1
    },
    tabGroups: {get: id => groups.get(id), update: (id, data) => groups.set(id, data)},
    alarms: {create() {}, clear() {}, onAlarm: event()}
  };
  runInNewContext(worker, {chrome, console});
  const mark = (id, active) => new Promise(resolve => {
    chrome.runtime.onMessage.fire({active}, {tab: get(id), id: "test", frameId: 0}, resolve);
  });
  return {tabs, groups, mark};
}

test("each marker gets one group and removal is local", async () => {
  const {tabs, groups, mark} = setup();
  await Promise.all([mark(1, true), mark(1, true), mark(2, true)]);
  assert.equal(groups.size, 2);
  assert.equal(groups.get(tabs[0].groupId).title, "AI working now");
  assert.equal(groups.get(tabs[0].groupId).color, "purple");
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
