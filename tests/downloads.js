// SPDX-License-Identifier: GPL-3.0-only
// Run with node tests/downloads.js. The real connector sees only this fake
// browser, a fixed clock and an in-memory port. No profile or host is needed.
"use strict";
const assert = require("node:assert/strict");
const {readFileSync} = require("node:fs");
const {join} = require("node:path");
const test = require("node:test");
const vm = require("node:vm");

const asset = file => readFileSync(join(__dirname, "../assets/downloads", file), "utf8");
const source = asset("connector.js");
const started = "2027-01-01T12:00:00.000Z";
const recent = "2027-01-01T12:01:00.000Z";
const nextTurn = () => new Promise(setImmediate);

function item(id, extra = {}) {
  return {
    id, filename: "/private/dir/file-" + id + ".pdf", startTime: "2026-12-31T10:00:00.000Z",
    incognito: false, danger: "safe", state: "in_progress", paused: false, canResume: false,
    bytesReceived: 20, totalBytes: 100, url: "https://example.invalid/private",
    referrer: "https://example.invalid/referrer", ...extra
  };
}

function event() {
  const handlers = [];
  return {
    addListener: fn => handlers.push(fn),
    emit: arg => handlers.forEach(fn => fn(arg))
  };
}

function browser(records, family = "browser") {
  const ports = [], operations = [], queries = [];
  let timer, uuid = 0, serial = 0, now = started;
  const runtime = {
    onStartup: event(), onInstalled: event(),
    connectNative(host) {
      const port = {
        host, messages: [], onMessage: event(), onDisconnect: event(),
        postMessage(message) {
          this.messages.push(JSON.parse(JSON.stringify(message)));
        }
      };
      ports.push(port);
      return port;
    }
  };
  const action = {onClicked: event(), setBadgeText: async () => {}, setTitle: async () => {}};
  const downloads = {
    onCreated: event(), onChanged: event(), onErased: event(),
    async search(query) {
      queries.push(query);
      return records
        .filter(d => (query.id === undefined || query.id === d.id) &&
          (!query.state || query.state === d.state) &&
          (!query.startedAfter || d.startTime > query.startedAfter))
        .sort((a, b) => b.startTime.localeCompare(a.startTime))
        .slice(0, query.limit || records.length)
        .map(d => ({...d}));
    }
  };
  for (const op of ["pause", "resume", "cancel", "show"]) {
    downloads[op] = id => {
      operations.push([op, id]);
      // Chromium show() is void. Firefox returns a promise of a boolean.
      if (op === "show") return family === "browser" ? Promise.resolve(true) : undefined;
      return Promise.resolve();
    };
  }
  vm.runInNewContext(source, {
    [family]: {runtime, downloads, action},
    Date: class { toISOString() { return now; } },
    crypto: {randomUUID: () => "00000000-0000-4000-8000-" + String(++uuid).padStart(12, "0")},
    setTimeout: (run, ms) => (timer = {run, ms}),
    clearTimeout: id => { if (id === timer) timer = undefined; }
  }, {filename: "connector.js"});
  const current = () => ports.at(-1);
  assert.equal(ports.length, 1);
  assert.equal(current().host, "io.asterdesktop.lumen");
  assert.equal(queries.length, 0);
  assert.equal(timer, undefined);
  return {
    downloads, action, ports, queries, operations, current,
    clock: value => { now = value; },
    ready: () => current().onMessage.emit({type: "ready"}),
    delay: () => timer?.ms,
    async tick() {
      assert.ok(timer, "expected a scheduled browser refresh");
      const {run} = timer;
      timer = undefined;
      await run();
      return current().messages.at(-1);
    },
    async request(row, action) {
      const port = current();
      const seq = ++serial;
      port.onMessage.emit({serial: seq, action, id: row.id, token: row.token, state: row.state});
      await nextTurn();
      const acks = port.messages.filter(m => m.type === "ack" && m.serial === seq);
      if (port !== current()) assert.equal(acks.length, 0);
      else assert.equal(acks.length, 1);
      return acks[0]?.ok;
    }
  };
}

test("manifests grant only downloads and native messaging outside private windows", () => {
  for (const name of ["chromium", "firefox"]) {
    const manifest = JSON.parse(asset(name + ".json"));
    assert.deepEqual(manifest.permissions.sort(), ["downloads", "nativeMessaging"]);
    assert.equal(manifest.incognito, "not_allowed");
    for (const key of ["externally_connectable", "host_permissions", "content_scripts",
      "web_accessible_resources", "optional_permissions", "optional_host_permissions"]) {
      assert.equal(manifest[key], undefined);
    }
  }
});

test("wait for consent and share only active or current-session public downloads", async () => {
  const h = browser([
    item(1), item(2, {incognito: true}), item(3, {incognito: undefined}),
    item(4, {state: "complete"}), item(5, {startTime: recent, state: "complete"}),
    item(-1), item(0x100000000), item(7, {filename: ""})
  ]);
  h.downloads.onCreated.emit(item(9));
  h.downloads.onChanged.emit({});
  assert.equal(h.queries.length, 0);
  assert.equal(h.delay(), undefined);
  assert.deepEqual(h.current().messages, []);
  h.ready();
  const snapshot = await h.tick();
  assert.deepEqual(snapshot.items.map(d => d.id), [1, 5]);
  assert.equal(snapshot.items[0].name, "file-1.pdf");
  assert.deepEqual(Object.keys(snapshot.items[0]).sort(),
    ["id", "name", "received", "resumable", "state", "token", "total"]);
  assert.doesNotMatch(JSON.stringify(snapshot), /private|example\.invalid|https:|referrer/);
  assert.equal(h.queries.find(q => q.startedAfter).startedAfter, started);
  assert.equal(h.delay(), 1000);
});

test("names and sizes stay within the native protocol bounds", async () => {
  const h = browser([
    item(1, {filename: "/dir/   "}), item(2, {filename: "/dir/.."}),
    item(3, {filename: "C:\\dir\\\u202efile\n.txt", totalBytes: -1, bytesReceived: 2 ** 53}),
    item(4, {filename: "📂".repeat(300)})
  ]);
  h.ready();
  const {items} = await h.tick();
  assert.deepEqual(items.map(d => d.name), ["…", "…", "�file�.txt", "📂".repeat(256)]);
  assert.equal(items[2].total, 0);
  assert.equal(items[2].received, 0);
});

for (const family of ["browser", "chrome"]) {
  test(family + " pause, resume, cancel and locate, including preexisting transfers", async () => {
    const record = item(7);
    const h = browser([record], family);
    h.ready();
    const [running] = (await h.tick()).items;
    assert.equal(await h.request(running, "show"), false);
    assert.equal(await h.request(running, "dismiss"), false);
    assert.equal(await h.request(running, "pause"), true);
    record.canResume = true;
    if (family === "browser") record.state = "interrupted";
    else record.paused = true;
    const [paused] = (await h.tick()).items;
    assert.equal(paused.state, "paused");
    assert.equal(await h.request(running, "cancel"), false);
    assert.equal(await h.request(paused, "resume"), true);
    Object.assign(record, {state: "in_progress", paused: false});
    const [active] = (await h.tick()).items;
    assert.equal(await h.request(active, "cancel"), true);
    record.state = "complete";
    const [done] = (await h.tick()).items;
    assert.equal(done.state, "completed");
    assert.equal(done.token, running.token);
    assert.equal(await h.request(done, "show"), true);
    assert.deepEqual(h.operations, [["pause", 7], ["resume", 7], ["cancel", 7], ["show", 7]]);
    if (family === "browser") {
      h.downloads.show = async () => false;
      assert.equal(await h.request(done, "show"), false);
    }
  });
}

test("unsafe, missing and interrupted items accept only applicable actions", async () => {
  const h = browser([
    item(1, {danger: "uncommon"}), item(2, {danger: undefined}),
    item(3, {startTime: recent, state: "complete", exists: false}),
    item(4, {startTime: recent, state: "interrupted", canResume: true}),
    item(5, {startTime: recent, state: "interrupted"})
  ]);
  h.ready();
  const {items} = await h.tick();
  assert.deepEqual(items.map(d => d.state), ["review", "review", "missing", "interrupted", "stopped"]);
  for (const action of ["show", "dismiss", "pause", "cancel", "resume"]) {
    assert.equal(await h.request(items[0], action), false);
  }
  assert.equal(await h.request(items[2], "show"), false);
  assert.equal(await h.request(items[4], "resume"), false);
  assert.equal(await h.request(items[3], "resume"), true);
  assert.deepEqual(h.operations, [["resume", 4]]);
});

test("fresh browser state and generation override stale controls", async () => {
  const record = item(3);
  const h = browser([record]);
  h.ready();
  const [initial] = (await h.tick()).items;
  for (const change of [{danger: "uncommon"}, {incognito: true}, {paused: true},
    {filename: "/private/replacement"}, {startTime: recent}]) {
    Object.assign(record, item(3), change);
    assert.equal(await h.request(initial, "pause"), false);
  }
  const [reused] = (await h.tick()).items;
  assert.notEqual(reused.token, initial.token);
  assert.equal(await h.request(initial, "cancel"), false);
  record.incognito = true;
  assert.deepEqual((await h.tick()).items, []);
  assert.deepEqual(h.operations, []);
});

for (const event of ["erase", "disconnect"]) {
  test(event + " during a pending lookup invalidates its command", async () => {
    const h = browser([item(50)]);
    h.ready();
    const [old] = (await h.tick()).items;
    let answer;
    h.downloads.search = () => new Promise(resolve => { answer = resolve; });
    const pending = h.request(old, "pause");
    if (event === "erase") h.downloads.onErased.emit(old.id);
    else {
      h.current().onDisconnect.emit();
      h.action.onClicked.emit();
    }
    answer([item(50)]);
    assert.equal(await pending, event === "erase" ? false : undefined);
    assert.deepEqual(h.operations, []);
  });
}

test("reconnect requires consent, discards tokens and clears hidden state", async () => {
  const h = browser([item(1), item(2, {state: "complete", startTime: recent})]);
  h.ready();
  const [running, done] = (await h.tick()).items;
  assert.equal(await h.request(done, "dismiss"), true);
  assert.deepEqual((await h.tick()).items.map(d => d.id), [1]);
  h.current().onDisconnect.emit();
  h.downloads.onCreated.emit(item(3, {incognito: true}));
  assert.equal(h.ports.length, 1);
  h.action.onClicked.emit();
  assert.equal(h.ports.length, 2);
  assert.equal(h.delay(), undefined);
  h.ready();
  const {items} = await h.tick();
  assert.deepEqual(items.map(d => d.id), [1, 2]);
  assert.notEqual(items[0].token, running.token);
  assert.equal(await h.request(running, "pause"), false);
  assert.deepEqual(h.operations, []);
});

test("a late snapshot cannot cross ports or resurrect finished history", async () => {
  const h = browser([item(1), item(2, {state: "complete", startTime: recent})]);
  const original = h.downloads.search;
  let release;
  h.downloads.search = query => query.state
    ? new Promise(resolve => { release = resolve; })
    : original(query);
  h.ready();
  const old = h.tick();
  h.current().onDisconnect.emit();
  h.clock("2027-01-01T12:02:00.000Z");
  h.downloads.search = original;
  h.action.onClicked.emit();
  h.ready();
  await h.tick();
  release([item(9)]);
  await old;
  assert.deepEqual(h.ports.map(p => p.messages), [[], []]);
  assert.deepEqual((await h.tick()).items.map(d => d.id), [1]);
});

test("active transfers take priority over recently finished downloads", async () => {
  const active = Array.from({length: 64}, (_, i) => item(i));
  const h = browser([item(64, {state: "complete", startTime: recent}), ...active]);
  h.ready();
  const snapshot = await h.tick();
  assert.deepEqual(snapshot.items.map(d => d.id), active.map(d => d.id));
  assert.equal(snapshot.more, true);
});

test("64 visible rows and overflow survive dismissal of recent items", async () => {
  const records = Array.from({length: 70}, (_, i) => item(i, {state: "complete", startTime: recent}));
  const h = browser(records);
  h.ready();
  const first = await h.tick();
  assert.equal(first.items.length, 64);
  assert.equal(first.more, true);
  for (const row of first.items.slice(0, 2)) assert.equal(await h.request(row, "dismiss"), true);
  const next = await h.tick();
  assert.deepEqual(next.items.map(d => d.id), Array.from({length: 64}, (_, i) => i + 2));
  assert.equal(next.more, true);
  for (const row of next.items.slice(0, 4)) assert.equal(await h.request(row, "dismiss"), true);
  const last = await h.tick();
  assert.equal(last.items.length, 64);
  assert.equal(last.more, false);
  assert.deepEqual(h.operations, []);
});

test("failed browser queries expose no exception details and retry", async () => {
  const h = browser([item(1)]);
  const search = h.downloads.search;
  h.downloads.search = async () => { throw new Error("private browser message"); };
  h.ready();
  assert.deepEqual(await h.tick(), {type: "unavailable"});
  assert.equal(h.delay(), 5000);
  h.downloads.search = search;
  assert.equal((await h.tick()).items.length, 1);
});
