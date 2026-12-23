#!/usr/bin/env node
// Dependency-free structural check for index.html.
// Run: node tools/check-site.mjs
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const file = resolve(root, "index.html");
const html = readFileSync(file, "utf8");
const errors = [];
const warnings = [];
const notes = [];

const err = (message) => errors.push(message);
const warn = (message) => warnings.push(message);
const attr = (tag, name) => {
  const match = tag.match(
    new RegExp(`\\b${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "i"),
  );
  return match ? (match[1] ?? match[2] ?? match[3] ?? "") : null;
};
const tags = (source, name) => [...source.matchAll(new RegExp(`<${name}\\b[^>]*>`, "gi"))].map((m) => m[0]);

// Static markup only: ids and hrefs inside app JS are templates, not real anchors.
const dataStart = html.indexOf('<script id="basan-data"');
const markup = dataStart === -1 ? html : html.slice(0, dataStart);

// 1. Required document metadata and security policy.
const metas = tags(html, "meta");
const metaBy = (key, value) =>
  metas.find((tag) => (attr(tag, key) || "").toLowerCase() === value.toLowerCase()) || null;

if (!/<meta\s+charset="utf-8">/i.test(html)) err("missing UTF-8 charset meta");
if (!metaBy("name", "viewport")) err("missing viewport meta");
if (!/<title>\s*[^<\s][^<]*<\/title>/i.test(html)) err("missing or empty <title>");
if (!metaBy("name", "referrer") || !/no-referrer/i.test(attr(metaBy("name", "referrer"), "content") || "")) {
  err("missing <meta name=\"referrer\" content=\"no-referrer\">");
}

const cspTag = metaBy("http-equiv", "content-security-policy");
if (!cspTag) {
  err("missing Content-Security-Policy meta");
} else {
  const policy = attr(cspTag, "content") || "";
  for (const directive of [
    "default-src 'none'",
    "script-src 'unsafe-inline'",
    "style-src 'unsafe-inline'",
    "img-src data:",
    "connect-src 'none'",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'none'",
  ]) {
    if (!policy.includes(directive)) err(`CSP is missing: ${directive}`);
  }
}

// 2. Self-contained resources: no remote scripts, styles, fonts, images, frames.
for (const tag of tags(html, "(?:script|link|img|iframe|source|video|audio)")) {
  const name = tag.match(/^<([a-z]+)/i)?.[1].toLowerCase() || "";
  const src = attr(tag, "src");
  const href = attr(tag, "href");
  if (src && /^(?:https?:)?\/\//i.test(src)) err(`${name} loads remote src: ${src}`);
  if (name === "link" && href && /^(?:https?:)?\/\//i.test(href)) {
    err(`link loads remote href: ${href}`);
  }
  if (name === "script" && src) err(`script must stay inline: ${src}`);
  if (name === "img" && src && !/^data:/i.test(src)) err(`image must stay inline: ${src}`);
  if ((name === "iframe" || name === "video" || name === "audio" || name === "source") && src) {
    err(`${name} must not load a resource: ${src}`);
  }
}

// 3. No network, dynamic code execution, forms, or inline event handlers.
if (/\b(fetch|XMLHttpRequest|WebSocket|EventSource|sendBeacon|importScripts)\s*\(/.test(html)) {
  err("network API call found");
}
if (/navigator\.serviceWorker|new\s+(?:Shared)?Worker\s*\(/.test(html)) {
  err("worker/service-worker API found");
}
if (/\beval\s*\(|new\s+Function\s*\(|document\.write\s*\(/.test(html)) {
  err("dynamic code execution found");
}
if (/\bjavascript:/i.test(html)) err("javascript: URL found");
if (/<form\b/i.test(markup)) err("form found; the site has no backend");
// The coupon slider is a local range control; text entry stays out.
if (/<textarea\b/i.test(markup) || tags(markup, "input").some((tag) => attr(tag, "type") !== "range")) {
  warn("form control found; the site has no backend");
}
if (/<[^>]+\son[a-z]+\s*=/i.test(markup)) err("inline event-handler attribute found");

// 4. Links: HTTPS, safe new-tab behavior, project GitHub allowlist.
for (const tag of tags(markup, "a")) {
  const href = attr(tag, "href");
  if (href === null) {
    warn("anchor without href");
    continue;
  }
  if (!/^https?:/i.test(href)) continue;
  if (!href.startsWith("https://")) err(`insecure external link: ${href}`);
  if ((attr(tag, "target") || "") === "_blank") {
    const rel = attr(tag, "rel") || "";
    if (!/\bnoopener\b/.test(rel) || !/\bnoreferrer\b/.test(rel)) {
      err(`target=_blank needs rel="noopener noreferrer": ${href}`);
    }
  }
  try {
    const host = new URL(href).host;
    // opengameart.org is the source page of the credited CC0 music.
    if (host !== "github.com" && host !== "opengameart.org") warn(`external host outside allowlist: ${host}`);
  } catch {
    err(`invalid URL: ${href}`);
  }
}

// 5. Duplicate ids and broken internal anchors/ARIA references.
const idList = [...markup.matchAll(/\bid="([^"]+)"/g)]
  .map((m) => m[1])
  .filter((id) => !id.includes("${"));
const ids = new Set();
const duplicates = new Set();
for (const id of idList) {
  if (ids.has(id)) duplicates.add(id);
  ids.add(id);
}
if (duplicates.size) err(`duplicate ids: ${[...duplicates].join(", ")}`);

for (const match of markup.matchAll(/\bhref="#([^"]*)"/g)) {
  const id = match[1];
  if (!id || id.includes("${")) continue;
  if (!ids.has(id)) err(`missing anchor target: #${id}`);
}
for (const name of ["aria-controls", "aria-labelledby", "aria-describedby"]) {
  for (const match of markup.matchAll(new RegExp(`\\b${name}="([^"]+)"`, "g"))) {
    for (const id of match[1].split(/\s+/)) {
      if (id && !id.includes("${") && !ids.has(id)) {
        err(`${name} points to missing id: #${id}`);
      }
    }
  }
}

// 6. Page structure the navigation and copy depend on.
for (const id of ["basan-specimens", "basan-statues", "basan-music"]) {
  if (!html.includes(`<script id="${id}" type=`)) err(`missing #${id} data block`);
}
const sections = ["intro", "hero", "plain-english", "showcase", "architecture", "uses", "benchmarks", "get-started"];
for (const id of sections) {
  if (!ids.has(id)) err(`missing required section: #${id}`);
}

// 7. Embedded verification data JSON.
const dataMatch = html.match(
  /<script\s+id="basan-data"\s+type="application\/json">([\s\S]*?)<\/script>/,
);
if (!dataMatch) {
  err("missing #xuan-data JSON block");
} else {
  try {
    const meta = JSON.parse(dataMatch[1]);
    if (typeof meta.version !== "string" || typeof meta.solver !== "string") {
      err("#xuan-data is missing version/solver");
    }
    if (!Number.isFinite(meta.generated) || meta.generated <= 0) {
      err("#xuan-data is missing a valid generated timestamp");
    }
    if (!Array.isArray(meta.benchmarks) || meta.benchmarks.length === 0) {
      err("#xuan-data benchmarks must be a non-empty array");
    } else {
      for (const b of meta.benchmarks) {
        if (typeof b.file !== "string" || !b.file) err("benchmark entry missing file");
        if (!["proved", "checked", "falsified"].includes(b.status)) err(`bad benchmark status: ${b.status}`);
        if (!Number.isFinite(b.ms) || b.ms < 0) err(`bad ms for ${b.file}`);
      }
      notes.push(
        `data: ${meta.benchmarks.length} verified module runs, solver ${meta.solver}`,
      );
    }
  } catch (error) {
    err(`#xuan-data is not valid JSON: ${error.message}`);
  }
}

// 8. Encoding and placeholder damage.
if (html.includes("\uFFFD")) err("replacement character U+FFFD found (encoding damage)");
if (/\bTODO\b|\bFIXME\b/.test(html) || /lorem ipsum/i.test(html)) warn("placeholder text found");

// Report.
const size = (Buffer.byteLength(html) / 1024).toFixed(1);
console.log(`index.html: ${size} KB, ${html.split("\n").length} lines, ${idList.length} ids`);
for (const note of notes) console.log(`  ${note}`);
for (const warning of warnings) console.log(`  warn: ${warning}`);

if (errors.length) {
  console.error(`\n${errors.length} error(s):`);
  for (const error of errors) console.error(`  - ${error}`);
  process.exit(1);
}
console.log("site checks passed");
