// SPDX-License-Identifier: GPL-3.0-only
// In the browser's extension context only. No host permissions, content
// scripts, URL forwarding, persistent storage or web-accessible endpoints.
"use strict";
(() => {
  const api = globalThis.browser || globalThis.chrome;
  const HOST = "io.asterdesktop.lumen";
  const LIMIT = 64;
  let port = null;
  let timer;
  let updating = false;
  let refreshAgain = false;
  const seen = new Map();
  const hidden = new Map();
  // Firefox can represent a successful pause as an interruption.
  // Remember only requests acknowledged for this exact file generation.
  const pausedHere = new Map();
  let since = null;

  function status(connected) {
    api.action.setBadgeText({text: connected ? "" : "!"}).catch(() => {});
    api.action.setTitle({title: connected ? "Lumen Downloads" :
      "Open Transfer Manager to connect, then click here to retry"}).catch(() => {});
  }

  // An ID may be reused after history is cleared. Commands address a
  // specific generation and are checked against fresh browser state.
  function identity(item) {
    return String(item.startTime) + "\n" + item.filename;
  }

  function eligible(item) {
    return item && item.incognito === false && Number.isSafeInteger(item.id) &&
      item.id >= 0 && item.id <= 0xffffffff && item.startTime &&
      typeof item.filename === "string" && item.filename.length > 0;
  }

  function state(item) {
    if (item.danger !== "safe" && item.danger !== "accepted") return "review";
    if (item.state === "complete") return item.exists === false ? "missing" : "completed";
    if (item.state === "interrupted") {
      if (!item.canResume) return "stopped";
      return item.paused || pausedHere.get(item.id) === identity(item) ? "paused" : "interrupted";
    }
    if (item.state !== "in_progress") return "review";
    return item.paused ? "paused" : "running";
  }

  function record(item, token) {
    const name = item.filename.split(/[\\/]/).pop().replace(
      /[\x00-\x1f\x7f-\x9f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu, "�");
    const short = Array.from(name).slice(0, 256).join("");
    return {
      id: item.id, token, name: !short.trim() || short === "." || short === ".." ? "…" : short,
      state: state(item), resumable: item.canResume === true,
      received: Number.isSafeInteger(item.bytesReceived) && item.bytesReceived > 0 ? item.bytesReceived : 0,
      total: Number.isSafeInteger(item.totalBytes) && item.totalBytes > 0 ? item.totalBytes : 0
    };
  }

  // We expose active files and this session's changes only. Older
  // completed downloads, URLs, referrers and full paths stay in the browser.
  async function refresh() {
    if (!port || !since) return;
    if (updating) { refreshAgain = true; return; }
    updating = true;
    const link = port;
    try {
      const opts = {limit: LIMIT + 1, orderBy: ["-startTime"]};
      const [active, recent] = await Promise.all([
        api.downloads.search({...opts, state: "in_progress"}),
        api.downloads.search({...opts, startedAfter: since, limit: LIMIT + 1 + hidden.size})
      ]);
      const items = new Map();
      for (const d of active.concat(recent)) if (eligible(d)) items.set(d.id, d);
      // Keep preexisting transfers through their final state.
      const missing = [...seen.keys()].filter(id => !items.has(id));
      if (missing.length) {
        const extras = await Promise.all(missing.map(id => api.downloads.search({id}).catch(() => [])));
        for (const [d] of extras) if (eligible(d)) items.set(d.id, d);
      }
      if (port !== link) return;
      const next = new Map();
      const rows = [];
      let more = false;
      for (const item of items.values()) {
        const stamp = identity(item);
        if (hidden.get(item.id) === stamp) continue;
        if (rows.length === LIMIT) { more = true; break; }
        const old = seen.get(item.id);
        const token = old && old.stamp === stamp ? old.token : crypto.randomUUID();
        const row = record(item, token);
        next.set(item.id, {stamp, token, state: row.state});
        rows.push(row);
      }
      seen.clear();
      for (const [id, data] of next) seen.set(id, data);
      for (const [id, stamp] of pausedHere) {
        const current = seen.get(id);
        if (!current || current.stamp !== stamp || current.state !== "paused") pausedHere.delete(id);
      }
      link.postMessage({type: "snapshot", items: rows, more});
      if (rows.some(d => d.state === "running")) schedule(1000);
    } catch (_) {
      if (port === link) {
        link.postMessage({type: "unavailable"});
        schedule(5000);
      }
    } finally {
      updating = false;
      if (refreshAgain) { refreshAgain = false; schedule(100); }
    }
  }

  function schedule(delay = 120) {
    if (!port || !since) return;
    clearTimeout(timer);
    timer = setTimeout(refresh, delay);
  }

  async function command(link, message) {
    if (port !== link || !message || !Number.isSafeInteger(message.serial)) return;
    let ok = false;
    const {id, token, state: expected, action, serial} = message;
    try {
      const known = seen.get(id);
      if (!known || known.token !== token || known.state !== expected) return;
      const [item] = await api.downloads.search({id});
      // History deletion, another snapshot or disconnection may have
      // happened while the browser was answering the asynchronous query.
      const latest = seen.get(id);
      if (port !== link || !latest || latest.token !== token || latest.state !== expected ||
          !eligible(item) || item.id !== id || latest.stamp !== known.stamp ||
          known.stamp !== identity(item) || state(item) !== expected) return;
      const active = expected === "running" || expected === "paused";
      if (action === "pause" && expected === "running") {
        await api.downloads.pause(id);
        if (port === link) pausedHere.set(id, known.stamp);
      } else if (action === "resume" && item.canResume &&
                 (expected === "paused" || expected === "interrupted")) {
        await api.downloads.resume(id);
        if (port === link) pausedHere.delete(id);
      } else if (action === "cancel" && active) {
        await api.downloads.cancel(id);
      } else if (action === "show" && expected === "completed") {
        if (await api.downloads.show(id) === false) return;
      } else if (action === "dismiss" && !active && expected !== "review") {
        if (hidden.size >= 256) hidden.delete(hidden.keys().next().value);
        hidden.set(id, known.stamp);
      } else return;
      ok = true;
    } catch (_) {
      // Never include a browser error, URL, directory or HTTP response.
    } finally {
      if (port === link) {
        link.postMessage({type: "ack", serial, ok});
        schedule(0);
      }
    }
  }

  function connect() {
    if (port) { schedule(0); return; }
    try {
      const connectedAt = new Date().toISOString();
      const link = api.runtime.connectNative(HOST);
      port = link;
      link.onDisconnect.addListener(() => {
        void api.runtime.lastError;
        if (port === link) {
          port = null;
          since = null;
          hidden.clear();
          pausedHere.clear();
          clearTimeout(timer);
          seen.clear();
          status(false);
        }
      });
      link.onMessage.addListener(message => {
        if (port !== link) return;
        if (message && message.type === "ready" && !since) {
          since = connectedAt;
          status(true);
          schedule(0);
        } else {
          void command(link, message);
        }
      });
    } catch (_) { status(false); }
  }

  api.runtime.onStartup.addListener(connect);
  api.runtime.onInstalled.addListener(connect);
  api.action.onClicked.addListener(connect);
  api.downloads.onCreated.addListener(item => {
    if (item.incognito === false) connect();
  });
  api.downloads.onChanged.addListener(() => schedule());
  api.downloads.onErased.addListener(id => {
    seen.delete(id);
    hidden.delete(id);
    pausedHere.delete(id);
    schedule(0);
  });
  connect();
})();
