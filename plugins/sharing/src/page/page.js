"use strict";
const languages = JSON.parse(document.getElementById("texts").textContent);
const language = (navigator.languages || []).map((name) => name.split("-")[0]).find((name) => name in languages) || "en";
const texts = languages[language];
document.documentElement.lang = language;
const at = (id) => document.getElementById(id);
const t = (key, values = {}) => texts[key].replace(/\{(\w+)\}/g, (_, name) => values[name]);
let base = "/" + location.pathname.split("/")[1];
let ended = false;

function size(bytes) {
  const units = ["bytes", "KB", "MB", "GB", "TB"];
  let unit = 0;
  while (bytes >= 1024 && unit < units.length - 1) { bytes /= 1024; unit += 1; }
  const digits = unit && bytes < 10 ? 1 : 0;
  return `${bytes.toLocaleString(language, { minimumFractionDigits: digits, maximumFractionDigits: digits })} ${units[unit]}`;
}

// Shows one moment. Everything that is not named is hidden.
function show(head, { hint = "", code = false, bar = null, act = null, list = false, choose = false, all = false } = {}) {
  const changed = at("head").textContent !== head;
  at("head").textContent = head;
  at("hint").textContent = hint;
  at("hint").hidden = !hint;
  at("code").hidden = !code;
  at("bar").hidden = bar === null;
  if (bar !== null) at("bar").value = bar;
  at("files").hidden = !list;
  at("choose").hidden = !choose;
  at("all").hidden = !all;
  at("act").hidden = !act;
  if (act) {
    at("act").textContent = act.text;
    at("act").className = act.quiet ? "quiet" : "";
    at("act").onclick = act.run;
  }
  if (changed) at("head").focus({ preventScroll: true });
}

async function call(method, path, body) {
  const answer = await fetch(base + "/" + path, { method, body, cache: "no-store" });
  if (!answer.ok) throw answer.status;
  return answer.json();
}

function closed() {
  ended = true;
  show(t("closed"), { hint: t("closed.hint") });
}

const wait = (time) => new Promise((done) => setTimeout(done, time));

// The PC may close the page at any time. Three misses in a row are more than a short break.
async function watch() {
  for (let missed = 0; !ended; ) {
    await wait(3000);
    // While files are on their way, that is found out and mended there.
    if (document.hidden || running) { missed = 0; continue; }
    try { await call("GET", "state"); missed = 0; } catch { missed += 1; }
    if (missed === 3 && !ended) closed();
  }
}

function give({ files, all }) {
  const link = (number, file) => {
    const row = document.createElement("a");
    row.href = `${base}/file/${number}`;
    row.download = file.name;
    for (const [part, text] of [["name", file.name], ["size", size(file.size)]]) {
      const cell = document.createElement("span");
      cell.className = part;
      cell.textContent = text;
      row.append(cell);
    }
    const item = document.createElement("li");
    item.append(row);
    return item;
  };
  at("files").replaceChildren(...files.map((file, number) => link(number, file)));
  if (all) {
    at("all").href = `${base}/file/${files.length}`;
    at("all").download = all.name;
    at("all").textContent = `${t("save.all")} (${size(all.size)})`;
  }
  show(t("give"), { hint: t("give.hint"), code: true, list: true, all: Boolean(all) });
}

function take() {
  at("input").value = "";
  show(t("take"), { hint: t("take.hint"), code: true, choose: true });
}

function failed(state) {
  if (ended) return;
  const known = state in texts ? state : "failed";
  show(t(known), { hint: texts[known + ".hint"] || "", act: { text: t("again"), run: take } });
}

// One file from `start` on. Its promise ends with what the PC says about it.
function put(file, number, start, moved) {
  return new Promise((done) => {
    const request = new XMLHttpRequest();
    running = request;
    // Some phones do not notice that the Wi-Fi is gone.
    let timer = 0;
    const alive = () => { clearTimeout(timer); timer = setTimeout(() => request.abort(), 20000); };
    const end = (state) => { clearTimeout(timer); done(state); };
    request.open("PUT", `${base}/file/${number}`);
    request.setRequestHeader("Upload-Offset", start);
    request.upload.onprogress = (event) => { alive(); moved(start + event.loaded); };
    request.onload = () => end(request.status === 200 ? JSON.parse(request.responseText).state : "stopped");
    request.onerror = request.onabort = () => end("connection_lost");
    alive();
    request.send(file.slice(start));
  });
}
let running = null;

// After a break: how much of the file the PC has. Waits as long as the PC does.
async function again(number, isStopped) {
  for (const end = Date.now() + 60000; Date.now() < end && !isStopped();) {
    await wait(2000);
    // Some phones never say that a question got lost.
    const lost = wait(10000).then(() => { throw 0; });
    try { return await Promise.race([call("GET", "file/" + number), lost]); } catch {}
  }
  return { state: "connection_lost" };
}

async function send() {
  const files = [...at("input").files];
  if (!files.length) return;
  const total = files.reduce((sum, file) => sum + file.size, 0);
  const count = t(files.length === 1 ? "chosen.one" : "chosen.many", { count: files.length, size: size(total) });
  let stopped = false;
  const act = { text: t("cancel"), quiet: true, run: () => {
    stopped = true;
    running?.abort();
    call("POST", "cancel").catch(() => {});
  } };
  try {
    const list = JSON.stringify(files.map((file) => ({ name: file.name, size: file.size })));
    let { state } = await call("POST", "offer", list);
    if (state === "waiting") show(t("waiting"), { hint: `${t("waiting.hint")} ${count}`, code: true, act });
    while (state === "waiting") {
      await wait(700);
      ({ state } = await call("GET", "state"));
    }
    let before = 0;
    for (const [number, file] of files.entries()) {
      if (state !== "yes") break;
      const head = t("sending", { number: number + 1, count: files.length });
      const moved = (now) => show(head, { hint: t("keep.open"), bar: total ? (before + now) / total : 1, act });
      moved(0);
      state = await put(file, number, 0, moved);
      while (state === "connection_lost" && !stopped) {
        show(t("broken"), { hint: t("connection_lost.hint"), act });
        const there = await again(number, () => stopped);
        state = there.state;
        if (state !== "yes" || there.whole) break;
        state = await put(file, number, there.have, moved);
      }
      before += file.size;
    }
    if (stopped) return failed("cancelled_there");
    if (state === "stopped") ({ state } = await call("GET", "state"));
    if (state !== "done") return failed(state);
    show(t("done"), { hint: count, act: { text: t("more"), run: take } });
  } catch {
    failed(stopped ? "cancelled_there" : "connection_lost");
  } finally {
    running = null;
  }
}

async function open() {
  document.title = t("title");
  at("code-text").textContent = t("code");
  at("choose-text").textContent = t("choose");
  at("input").onchange = send;
  const kind = document.body.dataset.kind;
  if (kind !== "page") return show(t(kind), { hint: t(kind + ".hint") });
  show(t("opening"));
  try {
    const page = await call("POST", "open");
    // From now on only this phone knows the address, and loading the page again works.
    base = "/" + page.pass;
    history.replaceState(null, "", base);
    at("code-number").textContent = page.code;
    page.give ? give(page.give) : take();
    watch();
  } catch (status) {
    status === 410 ? show(t("used"), { hint: t("used.hint") }) : closed();
  }
}

open();
