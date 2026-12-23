use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::escape;
use crate::report::Record;

/// Render a single self-contained HTML file. Data is embedded, so the page
/// works from disk and can be published as-is.

pub fn render(records: &[Record], provider: &str, model: &str) -> String {
    let generated = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let objects: Vec<String> = records.iter().map(Record::json_object).collect();
    let data = format!(
        "{{\"provider\":\"{}\",\"model\":\"{}\",\"generated\":{},\"records\":[{}]}}",
        escape(provider),
        escape(model),
        generated,
        objects.join(",")
    );
    // Avoid a task/error string closing the data script tag.
    let data = data.replace("</", "<\\/");
    TEMPLATE.replace("__XUAN_DATA__", &data)
}

const TEMPLATE: &str = r####"
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<meta name="theme-color" content="#101714">
<meta name="description" content="Xuan is a typed language for DeepSeek subagents: one file, readable Rust out. Across 24 tasks: 11.4% fewer tokens than native Rust, 200% more output from Rust, and 33.4% lower cost per success.">
<title>Xuan 玄 · the language for DeepSeek subagents</title>
<link rel="icon" id="favicon" href="data:,">
<style>
  :root {
    color-scheme: dark;
    --bg: #101714;
    --bg-2: #141c18;
    --panel: #192720;
    --panel-2: #1f3027;
    --ink: #D9E8DC;
    --ink-2: #C6D8CC;
    --muted: #9DB3A5;
    --faint: #7E9586;
    --rule: rgba(217, 232, 220, 0.12);
    --rule-strong: rgba(217, 232, 220, 0.23);
    --cinnabar: #65B891;
    --cinnabar-soft: #8FD8B8;
    --accent: #65B891;
    --accent-soft: #8FD8B8;
    --secondary: #284B3B;
    --surface: #192720;
    --on-accent: #101714;
    --blue: #A7D8C2;
    --blue-soft: #C6E9D8;
    --ochre: #4F8A6D;
    --graphite: #7E9586;
    --pine: #65B891;
    --warn: #C6D8CC;
    --code-bg: #0B120F;
    --code-ink: #D9E8DC;
    --radius: 4px;
    --maxw: 1180px;
    --ease: cubic-bezier(.22, 1, .36, 1);
    --ease-out: cubic-bezier(.16, 1, .3, 1);
    --sans: "Segoe UI Variable Text", "Segoe UI", "Bahnschrift", "Microsoft YaHei UI", "PingFang SC", system-ui, sans-serif;
    --display: "Segoe UI Variable Display", "Bahnschrift", "Segoe UI", "Microsoft YaHei UI", "PingFang SC", sans-serif;
    --mono: "Cascadia Code", "Cascadia Mono", "Sarasa Mono SC", "Microsoft YaHei UI", "SFMono-Regular", Consolas, "Liberation Mono", monospace;
  }
  * { box-sizing: border-box; }
  html { scroll-behavior: smooth; scroll-padding-top: 92px; }
  body {
    margin: 0;
    background: var(--bg);
    color: var(--ink);
    font: 15.5px/1.65 var(--sans);
    overflow-x: hidden;
    -webkit-font-smoothing: antialiased;
    text-rendering: optimizeLegibility;
  }
  body::before {
    content: "";
    position: fixed;
    inset: 0;
    z-index: -2;
    pointer-events: none;
    background:
      radial-gradient(820px 620px at 82% -8%, rgba(101, 184, 145, 0.12), transparent 68%),
      radial-gradient(680px 540px at -8% 12%, rgba(101, 184, 145, 0.08), transparent 70%),
      linear-gradient(180deg, #101714 0%, #101714 56%, #101714 100%);
  }
  .page-texture {
    position: fixed;
    inset: 0;
    z-index: -1;
    pointer-events: none;
    opacity: .5;
    background-image:
      radial-gradient(rgba(217, 232, 220, .12) .6px, transparent .6px),
      linear-gradient(rgba(217, 232, 220, .025) 1px, transparent 1px),
      linear-gradient(90deg, rgba(217, 232, 220, .025) 1px, transparent 1px);
    background-size: 28px 28px, 112px 112px, 112px 112px;
    mask-image: radial-gradient(120% 82% at 50% 0%, #000 0 52%, transparent 92%);
  }
  ::selection { background: var(--cinnabar); color: #101714; }
  a { color: var(--blue-soft); text-underline-offset: 3px; }
  a:hover { color: var(--ink); }
  button { font: inherit; }
  button, a { -webkit-tap-highlight-color: transparent; }
  :focus-visible { outline: 1px solid var(--cinnabar-soft); outline-offset: 3px; border-radius: 2px; }
  .skip {
    position: fixed; left: 16px; top: -80px; z-index: 200;
    background: var(--ink); color: var(--bg); padding: 10px 14px; border-radius: 2px;
    font: 700 11px/1 var(--mono); text-decoration: none;
  }
  .skip:focus { top: 12px; }
  .sr-only {
    position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px;
    overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0;
  }
  .i { width: 14px; height: 14px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; vertical-align: -2px; }
  .i-sm { width: 11px; height: 11px; }
  .muted { color: var(--muted); }
  .hl { color: var(--cinnabar-soft); font-weight: 650; }
  .warn { color: var(--warn); }
  .wrap { width: min(var(--maxw), calc(100% - 48px)); margin: 0 auto; }

  .progress { position: fixed; top: 0; left: 0; right: 0; height: 2px; z-index: 120; background: transparent; }
  .progress i { display: block; height: 100%; width: 0; background: linear-gradient(90deg, var(--cinnabar), var(--blue)); }

  .topbar {
    position: fixed; top: 0; left: 0; right: 0; z-index: 110;
    display: flex; align-items: center; gap: 28px;
    height: 72px; padding: 0 max(24px, calc((100% - var(--maxw)) / 2));
    border-bottom: 1px solid transparent;
    transition: background .35s, border-color .35s, backdrop-filter .35s;
  }
  .topbar.scrolled {
    background: rgba(16, 23, 20, .86);
    border-bottom-color: var(--rule);
    backdrop-filter: blur(18px) saturate(140%);
  }
  .brand { display: inline-flex; align-items: center; gap: 11px; color: var(--ink); text-decoration: none; flex: none; }
  .brand-mark {
    display: grid; place-items: center; width: 30px; height: 30px;
    border: 1px solid var(--cinnabar); color: var(--cinnabar-soft); border-radius: 2px;
    font: 500 16px/1 "Microsoft YaHei UI", var(--sans);
  }
  .brand-word { font: 500 21px/1 var(--display); letter-spacing: -.02em; }
  .nav { display: flex; align-items: center; gap: 26px; margin-left: auto; }
  .nav a {
    position: relative; padding: 9px 0; color: var(--muted); text-decoration: none;
    font: 600 12px/1 var(--sans); letter-spacing: .01em;
  }
  .nav a::after {
    content: ""; position: absolute; left: 0; right: 0; bottom: 2px; height: 1px;
    background: var(--cinnabar); transform: scaleX(0); transform-origin: left;
    transition: transform .24s var(--ease);
  }
  .nav a:hover { color: var(--ink); }
  .nav a:hover::after, .nav a[aria-current="true"]::after { transform: scaleX(1); }
  .nav a[aria-current="true"] { color: var(--ink); }
  .top-actions { display: flex; align-items: center; gap: 8px; margin-left: 4px; }
  .icon-btn {
    display: inline-grid; place-items: center; width: 32px; height: 32px;
    cursor: pointer; border: 1px solid var(--rule); border-radius: 2px;
    color: var(--muted); background: transparent;
    transition: color .18s, border-color .18s, background .18s;
  }
  .icon-btn:hover { color: var(--ink); border-color: var(--rule-strong); background: rgba(217, 232, 220, .04); }
  .icon-btn[aria-pressed="true"] { color: var(--cinnabar-soft); border-color: rgba(101, 184, 145, .55); }
  #amb-toggle:disabled { opacity: .35; cursor: not-allowed; }
  #amb-toggle[aria-pressed="true"] { color: var(--accent); border-color: rgba(101, 184, 145, .55); background: rgba(101, 184, 145, .06); }
  #amb-toggle[aria-pressed="true"] svg { animation: padPulse 3.2s ease-in-out infinite; }
  #amb-toggle[data-pending="true"] { border-style: dashed; }
  @keyframes padPulse { 50% { opacity: .55; } }
  .repo {
    display: inline-flex; align-items: center; gap: 7px; padding: 8px 10px;
    border: 1px solid var(--rule-strong); border-radius: 2px;
    color: var(--ink); text-decoration: none; font: 600 11px/1 var(--mono);
    transition: border-color .18s, background .18s;
  }
  .repo:hover { border-color: var(--ink); background: rgba(217, 232, 220, .05); }
  .menu-btn { display: none; }
  .mobile-nav { display: none; }

  .lang-gate {
    position: fixed; inset: 0; z-index: 300; display: none; place-items: center;
    padding: clamp(20px, 5vw, 56px); overflow: auto;
    background:
      radial-gradient(760px 560px at 78% 8%, rgba(101, 184, 145, .14), transparent 70%),
      radial-gradient(640px 520px at 6% 92%, rgba(40, 75, 59, .4), transparent 72%),
      #0b120f;
  }
  .lang-gate.on { display: grid; animation: gateIn .32s var(--ease-out) both; }
  .lang-gate.closing { animation: gateOut .28s var(--ease) forwards; pointer-events: none; }
  html.gate-open, html.gate-open body { overflow: hidden; }
  .lang-panel { position: relative; width: min(860px, 100%); border-top: 1px solid var(--rule-strong); padding-top: 28px; }
  .lang-close { position: absolute; right: 0; top: 0; }
  .lang-mark {
    display: grid; place-items: center; width: 44px; height: 44px; margin-bottom: 20px;
    border: 1px solid var(--accent); border-radius: 50%; color: var(--accent);
  }
  .lang-panel .kicker { margin-bottom: 12px; }
  .lang-panel h1 {
    margin: 0; font: 600 clamp(34px, 5vw, 56px)/1 var(--display);
    letter-spacing: -.045em; text-wrap: balance;
  }
  .lang-sub { max-width: 520px; margin: 14px 0 0; color: var(--muted); font-size: 13.5px; line-height: 1.6; }
  .lang-options {
    display: grid; grid-template-columns: 1fr 1fr; gap: 1px;
    margin-top: 32px; border: 1px solid var(--rule); background: var(--rule);
  }
  .lang-option {
    display: grid; grid-template-columns: auto 1fr; gap: 3px 12px; align-items: baseline;
    padding: 20px 18px; text-align: left; cursor: pointer; border: 0; border-radius: 0;
    color: var(--ink); background: var(--panel); transition: background .2s, color .2s;
  }
  .lang-option:hover, .lang-option:focus-visible { background: var(--panel-2); }
  .lang-option[aria-current="true"] { background: rgba(101, 184, 145, .07); box-shadow: inset 2px 0 0 var(--accent); }
  .lang-option .lang-code { color: var(--accent); font: 600 10px/1 var(--mono); letter-spacing: .12em; }
  .lang-option b { font: 600 20px/1.1 var(--display); letter-spacing: -.02em; }
  .lang-option small { grid-column: 2; color: var(--muted); font-size: 12px; line-height: 1.45; }
  .lang-hint { margin: 18px 0 0; color: var(--faint); font: 600 9.5px/1.4 var(--mono); }
  .lang-btn { width: 32px; padding: 0; }
  .lang-code { font: 600 9.5px/1 var(--mono); letter-spacing: .08em; }

  .intro {
    position: relative; min-height: 100svh; display: grid; place-items: center;
    padding: 116px 24px 96px; overflow: clip; border-bottom: 1px solid var(--rule);
    background: radial-gradient(720px 520px at 50% 42%, rgba(101, 184, 145, .13), transparent 72%);
  }
  .intro-ghost {
    position: absolute; left: 50%; top: 46%; transform: translate(-50%, -50%);
    color: transparent; -webkit-text-stroke: 1px rgba(217, 232, 220, .075);
    font: 600 46vw/1 var(--display); letter-spacing: -.08em;
    pointer-events: none; user-select: none;
  }
  .intro-inner {
    position: relative; z-index: 1; display: flex; flex-direction: column; align-items: center;
    text-align: center; max-width: 980px; opacity: 0; transform: translateY(18px);
  }
  html.intro-ready .intro-inner { opacity: 1; transform: none; transition: opacity .8s .1s var(--ease), transform .8s .1s var(--ease); }
  .intro-status {
    display: inline-flex; align-items: center; gap: 8px; margin: 0 0 26px;
    color: var(--accent); font: 600 9.5px/1 var(--mono); letter-spacing: .13em; text-transform: uppercase;
  }
  .intro-status i { width: 5px; height: 5px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 4px rgba(101, 184, 145, .12); }
  .intro-status span { color: var(--faint); letter-spacing: .06em; text-transform: none; }
  .intro-mark { position: relative; width: clamp(200px, 24vw, 300px); aspect-ratio: 1; display: grid; place-items: center; margin-bottom: 32px; }
  .intro-ring { position: absolute; inset: 4%; border: 1px solid rgba(101, 184, 145, .32); border-radius: 50%; opacity: 0; transform: scale(.82); }
  html.intro-ready .intro-ring { animation: introRing 1.2s .12s var(--ease-out) both; }
  .intro-particles { position: absolute; inset: 0; pointer-events: none; }
  .intro-particles span {
    position: absolute; left: 50%; top: 50%; color: var(--accent); opacity: 0;
    transform: translate(-50%, -50%) rotate(var(--a)) translateX(18px) scale(.7);
  }
  .intro-particles svg { width: 14px; height: 14px; filter: drop-shadow(0 0 8px rgba(101, 184, 145, .35)); }
  html.intro-ready .intro-particles span { animation: introEmit 1.35s var(--delay) var(--ease-out) both; }
  @keyframes introEmit {
    0% { opacity: 0; transform: translate(-50%, -50%) rotate(var(--a)) translateX(18px) scale(.7); }
    18% { opacity: .8; }
    100% { opacity: 0; transform: translate(-50%, -50%) rotate(var(--a)) translateX(var(--d)) scale(.95); }
  }
  .intro-tag { margin: 20px 0 0; color: var(--muted); font-size: clamp(15px, 1.5vw, 18px); line-height: 1.5; opacity: 0; }
  .intro-eyebrow { margin: 0 0 18px; }
  .intro h1 {
    margin: 0; max-width: 1000px; font: 600 clamp(44px, 6.6vw, 88px)/.96 var(--display);
    letter-spacing: -.065em; text-wrap: balance;
  }
  .intro-accent { color: var(--accent); }
  .intro-sub { max-width: 650px; margin: 24px 0 0; color: var(--muted); font-size: clamp(15px, 1.5vw, 18px); line-height: 1.65; }
  .intro-stats { display: flex; flex-wrap: wrap; justify-content: center; margin-top: 30px; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule); }
  .intro-stats div { padding: 13px 22px; border-left: 1px solid var(--rule); }
  .intro-stats div:first-child { border-left: 0; }
  .intro-stats b { display: block; color: var(--ink); font: 600 28px/1 var(--display); letter-spacing: -.035em; font-variant-numeric: tabular-nums; }
  .intro-stats span { display: block; margin-top: 7px; color: var(--faint); font: 600 9px/1.3 var(--mono); letter-spacing: .08em; text-transform: uppercase; }
  .intro-badges { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; margin-top: 24px; }
  .badge {
    display: inline-flex; align-items: center; gap: 7px; padding: 6px 9px;
    border: 1px solid var(--rule); border-radius: 2px; color: var(--muted);
    background: rgba(25, 39, 32, .55); font: 600 9.5px/1 var(--mono); letter-spacing: .04em;
  }
  .badge .i { width: 13px; height: 13px; color: var(--accent); }
  .intro-cue {
    display: inline-flex; align-items: center; gap: 12px; margin-top: 38px;
    color: var(--faint); text-decoration: none; font: 600 9.5px/1 var(--mono);
    letter-spacing: .14em; text-transform: uppercase;
  }
  .intro-cue i { position: relative; width: 1px; height: 38px; background: var(--rule-strong); overflow: hidden; }
  .intro-cue i::after { content: ""; position: absolute; left: 0; top: -40%; width: 1px; height: 40%; background: var(--accent); animation: scrollLine 2.1s ease-in-out infinite; }
  .intro-cue:hover { color: var(--ink); }
  html.intro-ready .intro h1, html.intro-ready .intro-tag, html.intro-ready .intro-cue {
    animation: riseIn .8s var(--ease-out) both;
  }
  html.intro-ready .intro h1 { animation-delay: 1.7s; }
  html.intro-ready .intro-tag { animation-delay: 1.95s; }
  html.intro-ready .intro-cue { animation-delay: 2.15s; }

  @keyframes gateIn { from { opacity: 0; } to { opacity: 1; } }
  @keyframes gateOut { to { opacity: 0; visibility: hidden; } }
  @keyframes introRing { to { opacity: 1; transform: scale(1); } }
  @keyframes riseIn { from { opacity: 0; transform: translateY(16px); } to { opacity: 1; transform: none; } }

  .hero-badges { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 16px; }
  .deepseek-strip {
    display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 28px; align-items: center;
    margin-top: 42px; padding: 24px 0;
    border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule);
  }
  .ds-icon {
    display: grid; place-items: center; width: 52px; height: 52px;
    border: 1px solid rgba(101, 184, 145, .35); border-radius: 2px;
    color: var(--accent); background: rgba(101, 184, 145, .06);
  }
  .ds-icon .i { width: 26px; height: 26px; }
  .ds-copy h3 { margin: 2px 0 8px; font: 600 24px/1.1 var(--display); letter-spacing: -.025em; }
  .ds-copy p { margin: 0; max-width: 640px; color: var(--muted); font-size: 13px; line-height: 1.6; }
  .ds-facts { display: flex; flex-wrap: wrap; gap: 24px; }
  .ds-facts div { min-width: 92px; }
  .ds-facts b { display: block; color: var(--ink); font: 600 21px/1 var(--display); letter-spacing: -.03em; }
  .ds-facts span { display: block; margin-top: 6px; color: var(--faint); font: 600 8.5px/1.3 var(--mono); letter-spacing: .07em; text-transform: uppercase; }


  .hero {
    position: relative; min-height: 0; padding: 104px 0 72px;
    display: flex; flex-direction: column; justify-content: center;
    overflow: clip; border-bottom: 1px solid var(--rule);
  }
  .hero-ghost {
    position: absolute; right: 4vw; top: 15vh; z-index: 0; pointer-events: none;
    color: transparent; -webkit-text-stroke: 1px rgba(217, 232, 220, .075);
    font: 600 34vw/1 var(--display); letter-spacing: -.08em;
  }
  .hero-grid {
    position: relative; z-index: 1;
    display: grid; grid-template-columns: minmax(0, 1.1fr) minmax(360px, .9fr);
    gap: clamp(36px, 5.5vw, 84px); align-items: center;
  }
  .hero-main { min-width: 0; }
  .eyebrow {
    display: flex; align-items: center; flex-wrap: wrap; gap: 10px; margin: 0;
    color: var(--muted); font: 600 10.5px/1.3 var(--mono);
    letter-spacing: .14em; text-transform: uppercase;
  }
  .eyebrow-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--cinnabar); box-shadow: 0 0 0 3px rgba(101, 184, 145, .13); }
  .eyebrow-dim { color: var(--faint); letter-spacing: .08em; }
  .hero h1 {
    margin: 24px 0 0; max-width: 720px;
    font: 600 clamp(38px, 4.2vw, 64px)/.98 var(--display);
    letter-spacing: -.045em; text-wrap: balance;
  }
  .hero h1 .line { display: block; overflow: hidden; padding-bottom: .09em; margin-bottom: -.09em; }
  .hero h1 .line > span { display: block; animation: lineUp .8s var(--ease-out) both; }
  .hero h1 .line:nth-child(2) > span { animation-delay: .11s; }
  .hero h1 em { font-style: normal; color: var(--accent); }
  html[lang="es"] .hero h1 { font-size: clamp(34px, 3.2vw, 48px); }
  html[lang="fr"] .hero h1 { font-size: clamp(36px, 3.6vw, 54px); }
  .lede {
    max-width: 600px; margin: 26px 0 0; color: var(--muted);
    font-size: clamp(15px, 1.35vw, 17.5px); line-height: 1.68;
  }
  .ledger {
    display: grid; grid-template-columns: repeat(4, minmax(0, 1fr));
    margin: 32px 0 30px; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule);
  }
  .ledger div { padding: 14px 15px 14px 0; border-right: 1px solid var(--rule); min-width: 0; }
  .ledger div:last-child { border-right: 0; padding-right: 0; }
  .ledger b {
    display: block; font: 600 clamp(24px, 2.5vw, 32px)/1 var(--display);
    letter-spacing: -.03em; font-variant-numeric: tabular-nums; white-space: nowrap;
  }
  .ledger span {
    display: block; margin-top: 8px; color: var(--muted);
    font: 600 9.5px/1.3 var(--mono); letter-spacing: .08em; text-transform: uppercase;
  }
  .hero-actions { display: flex; flex-wrap: wrap; gap: 10px; }
  .hero-meta { display: flex; align-items: center; gap: 7px; margin: 20px 0 0; color: var(--faint); font: 600 10px/1.4 var(--mono); letter-spacing: .04em; }
  .hero-meta .i { color: var(--accent); width: 15px; height: 15px; }
  .btn {
    display: inline-flex; align-items: center; justify-content: center; gap: 8px;
    padding: 11px 15px; border: 1px solid var(--rule-strong); border-radius: 2px;
    color: var(--ink); text-decoration: none; background: transparent;
    font: 600 12px/1 var(--sans); cursor: pointer;
    transition: color .18s, border-color .18s, background .18s, transform .18s;
  }
  .btn:hover { border-color: var(--ink); background: rgba(217, 232, 220, .05); transform: translateY(-1px); }
  .btn-primary { background: var(--ink); border-color: var(--ink); color: var(--bg); }
  .btn-primary:hover { background: var(--cinnabar-soft); border-color: var(--cinnabar-soft); color: #101714; }

  .specimen {
    position: relative; margin: 0; min-width: 0;
    background: var(--code-bg); border: 1px solid var(--rule-strong); border-radius: 3px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, .35);
    animation: specimenIn .9s .2s var(--ease-out) both;
  }
  .specimen figcaption {
    display: flex; justify-content: space-between; gap: 12px; padding: 11px 78px 11px 16px;
    border-bottom: 1px solid rgba(217, 232, 220, .13);
    color: #8FA99A; font: 600 9.5px/1.2 var(--mono); letter-spacing: .09em; text-transform: uppercase;
  }
  .specimen figcaption span:nth-child(2) { color: var(--ink-2); }
  .code-dots { display: flex; gap: 4px; align-items: center; }
  .code-dots i { width: 6px; height: 6px; border-radius: 50%; background: var(--accent); opacity: .9; }
  .code-dots i:nth-child(2) { background: var(--secondary, #284B3B); opacity: 1; }
  .code-dots i:nth-child(3) { background: var(--faint); opacity: .7; }
  .spec-code {
    margin: 0; padding: 16px 18px; max-height: 250px; overflow: auto;
    color: var(--code-ink); font: 500 11.5px/1.72 var(--mono); tab-size: 2;
  }
  .spec-foot {
    display: flex; justify-content: space-between; gap: 12px; padding: 10px 16px;
    border-top: 1px solid rgba(217, 232, 220, .13);
    color: var(--pine); font: 600 9.5px/1.2 var(--mono);
  }
  .scroll-cue {
    position: absolute; left: max(24px, calc((100% - var(--maxw)) / 2)); bottom: 26px;
    display: flex; align-items: center; gap: 14px; color: var(--faint); text-decoration: none;
    font: 600 9.5px/1 var(--mono); letter-spacing: .14em; text-transform: uppercase;
  }
  .scroll-cue i { position: relative; width: 38px; height: 1px; background: var(--rule-strong); overflow: hidden; }
  .scroll-cue i::after {
    content: ""; position: absolute; left: -30%; top: 0; width: 30%; height: 1px;
    background: var(--cinnabar); animation: scrollLine 2.2s ease-in-out infinite;
  }
  .scroll-cue:hover { color: var(--ink); }

  .section { width: min(var(--maxw), calc(100% - 48px)); margin: 0 auto; padding: 96px 0 0; }
  .section-head {
    display: grid; grid-template-columns: minmax(0, 1fr) 340px; gap: 48px; align-items: end;
    margin-bottom: 34px; padding-top: 22px; border-top: 1px solid var(--rule-strong);
  }
  .kicker {
    display: flex; align-items: center; gap: 10px; margin: 0 0 12px;
    color: var(--faint); font: 600 10px/1 var(--mono);
    letter-spacing: .13em; text-transform: uppercase;
  }
  .kicker span { color: var(--cinnabar-soft); }
  .section h2 {
    margin: 0; max-width: 820px;
    font: 600 clamp(32px, 4.4vw, 50px)/1.04 var(--display);
    letter-spacing: -.035em; text-wrap: balance;
  }
  .section-note { margin: 0 0 4px; color: var(--muted); font-size: 13px; line-height: 1.62; }
  .panel { position: relative; min-width: 0; padding: 26px 0 0; border-top: 1px solid var(--rule-strong); background: transparent; }
  .panel-kicker { margin: 0 0 9px; color: var(--faint); font: 600 10px/1.3 var(--mono); letter-spacing: .12em; text-transform: uppercase; }
  .panel h3 { margin: 0; font: 600 25px/1.08 var(--display); letter-spacing: -.022em; text-wrap: balance; }
  .panel p { color: var(--muted); font-size: 13.5px; line-height: 1.64; }
  .panel p strong { color: var(--ink); font-weight: 650; }
  .panel-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 22px; flex-wrap: wrap; }
  .small { font-size: 12px !important; }
  .stamp {
    flex: 0 0 auto; align-self: flex-start; color: var(--faint);
    border: 1px solid var(--rule); border-radius: 2px; padding: 5px 7px;
    font: 600 9.5px/1 var(--mono); letter-spacing: .08em; text-transform: uppercase;
  }

  .kpis {
    display: grid; grid-template-columns: repeat(4, minmax(0, 1fr));
    margin: 0 0 42px; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule);
  }
  .kpi { position: relative; min-width: 0; padding: 20px 22px 20px 0; border-right: 1px solid var(--rule); }
  .kpi:last-child { border-right: 0; padding-right: 0; }
  .kpi::before { content: ""; position: absolute; top: -1px; left: 0; width: 30px; height: 1px; background: var(--c, var(--cinnabar)); }
  .kpi-k { color: var(--faint); font: 600 10px/1.35 var(--mono); letter-spacing: .09em; text-transform: uppercase; }
  .kpi-value {
    display: block; margin-top: 12px; color: var(--ink);
    font: 600 clamp(29px, 3vw, 37px)/1 var(--display);
    letter-spacing: -.035em; font-variant-numeric: tabular-nums; white-space: nowrap;
  }
  .kpi-value.good { color: var(--ink); }
  .kpi-value.bad { color: var(--warn); }
  .kpi-value.gray { color: var(--graphite); }
  .kpi-s { margin-top: 9px; color: var(--muted); font-size: 11.5px; line-height: 1.42; }
  .kpi-s b { color: var(--ink); font-weight: 650; }

  .headline-grid { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(0, .8fr); gap: 48px; align-items: start; }
  .feature h3 { max-width: 680px; font-size: clamp(27px, 3.1vw, 39px); line-height: 1.05; }
  .feature h3 .hl { font-size: 1.04em; }
  .feature-top { display: flex; align-items: flex-start; justify-content: space-between; gap: 22px; }
  .feature-note { margin-top: 18px !important; padding-top: 14px; border-top: 1px solid var(--rule); font-size: 12px !important; }
  .duo-bars { display: grid; gap: 14px; margin-top: 24px; }
  .duo-row { display: grid; grid-template-columns: 92px minmax(0, 1fr) 118px; gap: 14px; align-items: center; }
  .duo-label { display: flex; align-items: center; gap: 7px; color: var(--muted); font: 600 10.5px/1 var(--mono); }
  .duo-label i { width: 7px; height: 7px; border-radius: 50%; background: var(--c); flex: 0 0 auto; }
  .duo-track { height: 8px; border-radius: 2px; background: rgba(217, 232, 220, .07); overflow: hidden; }
  .duo-fill {
    height: 100%; border-radius: 2px; background: var(--c);
    transform: scaleX(0); transform-origin: left;
    transition: transform .7s var(--ease-out);
  }
  .reveal.in .duo-fill { transform: scaleX(1); }
  .duo-value { text-align: right; color: var(--muted); font: 600 10.5px/1.2 var(--mono); font-variant-numeric: tabular-nums; }
  .duo-value b { color: var(--ink); font-weight: 700; }
  .explain { border-left: 1px solid var(--rule); padding-left: 30px; }
  .explain h3 { font-size: 24px; }
  .stat-list { margin: 20px 0 0; border-top: 1px solid var(--rule); }
  .stat-list div { display: flex; justify-content: space-between; gap: 16px; padding: 10px 0; border-bottom: 1px solid var(--rule); }
  .stat-list dt { color: var(--faint); font: 600 9.5px/1.3 var(--mono); letter-spacing: .06em; text-transform: uppercase; }
  .stat-list dd { margin: 0; color: var(--muted); font: 600 10.5px/1.3 var(--mono); text-align: right; font-variant-numeric: tabular-nums; }
  .stat-list dd b { color: var(--ink); font-weight: 700; }

  .surface-tabs {
    display: grid; grid-template-columns: repeat(4, minmax(0, 1fr));
    border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule);
    margin-bottom: 30px;
  }
  .surface-tab {
    position: relative; text-align: left; cursor: pointer; min-width: 0;
    padding: 20px 20px 18px 0; border: 0; border-right: 1px solid var(--rule); border-radius: 0;
    background: transparent; color: var(--muted);
    transition: color .2s, background .2s;
  }
  .surface-tab:last-child { border-right: 0; padding-right: 0; }
  .surface-tab:hover { background: rgba(217, 232, 220, .028); color: var(--ink); }
  .surface-tab[aria-selected="true"] { color: var(--ink); }
  .surface-tab[aria-selected="true"]::before {
    content: ""; position: absolute; top: -1px; left: 0; right: 19px; height: 2px; background: var(--c);
  }
  .surface-tab .num { color: var(--c); font: 600 10px/1 var(--mono); letter-spacing: .1em; }
  .surface-tab strong { display: block; margin: 10px 0 5px; font: 600 22px/1 var(--display); letter-spacing: -.02em; }
  .surface-tab .role { display: block; color: var(--faint); font: 600 9.5px/1.3 var(--mono); letter-spacing: .08em; text-transform: uppercase; }
  .surface-tab small { display: block; margin-top: 9px; color: var(--muted); font-size: 12px; line-height: 1.5; }

  .surfaces-grid { display: grid; grid-template-columns: minmax(0, 1.35fr) minmax(0, .65fr); gap: 40px; align-items: start; }
  .surface-why { position: sticky; top: 96px; min-width: 0; padding-top: 26px; border-top: 1px solid var(--rule-strong); }
  .surface-why h3 { margin: 0; font: 600 27px/1.05 var(--display); letter-spacing: -.02em; }
  .surface-why h3 .role { display: block; margin-top: 6px; color: var(--faint); font: 600 9.5px/1.3 var(--mono); letter-spacing: .09em; text-transform: uppercase; }
  .surface-why p { color: var(--muted); font-size: 13px; line-height: 1.6; }
  .diff-label { margin: 20px 0 8px; color: var(--faint); font: 600 9.5px/1 var(--mono); letter-spacing: .1em; text-transform: uppercase; }
  .diff-strip { display: flex; flex-wrap: wrap; gap: 6px; }
  .diff-chip {
    display: inline-flex; align-items: center; gap: 7px; padding: 6px 8px;
    border: 1px solid var(--rule); border-radius: 2px; color: var(--muted);
    background: rgba(217, 232, 220, .025); font: 600 10px/1 var(--mono);
  }
  .diff-chip b { color: var(--ink); font-weight: 700; }
  .diff-chip i { color: var(--faint); font-style: normal; }
  .surface-facts { margin-top: 22px; border-top: 1px solid var(--rule); }
  .surface-facts div { display: flex; justify-content: space-between; gap: 16px; padding: 9px 0; border-bottom: 1px solid var(--rule); }
  .surface-facts span { color: var(--faint); font: 600 9.5px/1.3 var(--mono); letter-spacing: .07em; text-transform: uppercase; }
  .surface-facts b { color: var(--ink-2); font-weight: 600; font-size: 10.5px; text-align: right; }

  .code-panel {
    padding: 0; overflow: hidden; border: 1px solid var(--rule-strong); border-radius: 3px;
    background: var(--code-bg);
  }
  .code-top { display: flex; align-items: center; gap: 12px; padding: 12px 16px; border-bottom: 1px solid rgba(217, 232, 220, .12); background: rgba(255, 255, 255, .018); }
  .code-file { display: flex; align-items: center; gap: 8px; color: var(--code-ink); font: 600 10.5px/1 var(--mono); }
  .code-file i { width: 6px; height: 6px; border-radius: 50%; background: var(--c, var(--cinnabar)); flex: 0 0 auto; }
  .code-role { margin-left: auto; color: #7E9586; font: 600 9.5px/1 var(--mono); letter-spacing: .08em; text-transform: uppercase; }
  .code-actions { display: flex; align-items: center; gap: 8px; }
  .ghost-btn {
    display: inline-flex; align-items: center; gap: 7px; cursor: pointer;
    border: 1px solid rgba(217, 232, 220, .18); border-radius: 2px; color: #C6D8CC;
    background: transparent; padding: 6px 9px; font: 600 9.5px/1 var(--mono);
    transition: color .18s, border-color .18s, background .18s;
  }
  .ghost-btn:hover { color: var(--ink); border-color: rgba(217, 232, 220, .4); background: rgba(255, 255, 255, .04); }
  .ghost-btn.copied { color: var(--pine); border-color: rgba(101, 184, 145, .45); }
  .code {
    margin: 0; padding: 22px 20px; overflow: auto; max-height: 520px;
    background: var(--code-bg); color: var(--code-ink);
    font: 500 12.5px/1.75 var(--mono); tab-size: 2;
  }
  .code .kw, .spec-code .kw { color: #65B891; }
  .code .ty, .spec-code .ty { color: #A7D8C2; }
  .code .str, .spec-code .str { color: #C6D8CC; }
  .code .num, .spec-code .num { color: #D9E8DC; }
  .code .com, .spec-code .com { color: #758B7C; font-style: italic; }
  .code .fn, .spec-code .fn { color: #D9E8DC; }
  .runbar { display: flex; align-items: center; gap: 12px; padding: 11px 16px; border-top: 1px solid rgba(217, 232, 220, .12); }
  .run-btn {
    display: inline-flex; align-items: center; gap: 7px; cursor: pointer;
    border: 0; border-radius: 2px; padding: 8px 10px;
    color: #101714; background: var(--cinnabar); font: 600 9.5px/1 var(--mono);
    transition: background .18s, transform .18s;
  }
  .run-btn:hover { background: var(--cinnabar-soft); transform: translateY(-1px); }
  .run-note { color: #7E9586; font: 600 9.5px/1.3 var(--mono); }
  .sample-output {
    margin: 0; padding: 0 16px; max-height: 0; overflow: hidden;
    border-top: 0 solid rgba(217, 232, 220, .12); background: #0B120F;
    color: var(--pine); font: 500 11.5px/1.75 var(--mono);
    transition: max-height .45s var(--ease), padding .45s var(--ease), border-top-width .45s;
  }
  .sample-output.on { max-height: 180px; padding: 13px 16px; border-top-width: 1px; }
  .sample-output .dim { color: #7E9586; }
  .sample-output .out { color: var(--ink); }

  .syntax-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 48px; margin-bottom: 38px; }
  .keyword-map { display: grid; grid-template-columns: repeat(5, minmax(0,1fr)); margin-top: 22px; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule); }
  .keyword-map div { padding: 15px 12px 15px 0; border-right: 1px solid var(--rule); min-width: 0; }
  .keyword-map div:last-child { border-right: 0; }
  .keyword-map b { display: block; color: var(--accent); font: 600 28px/1 "Microsoft YaHei UI", var(--sans); }
  .keyword-map span { display: block; margin-top: 8px; color: var(--ink-2); font: 600 10px/1 var(--mono); }
  .keyword-map i { display: block; margin-top: 4px; color: var(--faint); font: 500 9px/1.2 var(--mono); font-style: normal; }
  .syntax-stats { display: flex; flex-wrap: wrap; margin-top: 22px; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule); }
  .syntax-stats div { padding: 14px 18px 14px 0; margin-right: 18px; border-right: 1px solid var(--rule); }
  .syntax-stats div:last-child { border-right: 0; margin-right: 0; padding-right: 0; }
  .syntax-stats b { display: block; color: var(--ink); font: 600 23px/1 var(--display); letter-spacing: -.035em; font-variant-numeric: tabular-nums; }
  .syntax-stats span { display: block; margin-top: 7px; color: var(--faint); font: 600 8.5px/1.3 var(--mono); letter-spacing: .07em; text-transform: uppercase; }
  .task-panel { margin-top: 10px; }
  .task-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin-top: 18px; }
  .task-code { border: 1px solid var(--rule); border-radius: 2px; background: var(--code-bg); overflow: hidden; min-width: 0; }
  .task-code-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 10px 12px; border-bottom: 1px solid rgba(217,232,220,.12); color: var(--faint); font: 600 9px/1 var(--mono); letter-spacing: .06em; text-transform: uppercase; }
  .task-code-head .lang { color: var(--accent); }
  .task-pre { margin: 0; padding: 16px; max-height: 380px; overflow: auto; background: var(--code-bg); color: var(--code-ink); font: 500 11px/1.65 var(--mono); tab-size: 2; }
  .task-pre .kw { color: var(--accent); }
  .task-pre .ty { color: var(--ink-2); }
  .task-pre .str { color: #C6D8CC; }
  .task-pre .num { color: var(--ink); }
  .task-pre .com { color: #758B7C; font-style: italic; }
  .bench-grid { display: grid; grid-template-columns: minmax(0, 1.35fr) minmax(0, .65fr); gap: 48px; align-items: start; }
  .chart-tools { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .seg { display: inline-flex; border: 1px solid var(--rule); border-radius: 2px; overflow: hidden; }
  .seg button {
    cursor: pointer; border: 0; border-right: 1px solid var(--rule); padding: 7px 9px;
    color: var(--faint); background: transparent; font: 600 9.5px/1 var(--mono);
    transition: color .18s, background .18s;
  }
  .seg button:last-child { border-right: 0; }
  .seg button:hover { color: var(--ink); }
  .seg button.on { color: var(--bg); background: var(--ink); }
  .bars { display: grid; gap: 8px; margin-top: 22px; }
  .bar-row {
    display: grid; grid-template-columns: 150px minmax(0, 1fr) 112px; gap: 12px; align-items: center;
    padding: 7px 0; border-bottom: 1px solid rgba(217, 232, 220, .07);
    transition: background .18s;
  }
  .bar-row:hover { background: rgba(217, 232, 220, .025); }
  .bar-label { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .bar-label i { width: 7px; height: 7px; border-radius: 50%; background: var(--c); flex: 0 0 auto; }
  .bar-label b { font-size: 12px; font-weight: 650; white-space: nowrap; }
  .bar-label small { color: var(--faint); font: 600 9.5px/1 var(--mono); white-space: nowrap; }
  .bar-track { position: relative; height: 16px; border-radius: 2px; background: rgba(217, 232, 220, .06); }
  .bar-track .mid { position: absolute; left: 50%; top: -3px; bottom: -3px; width: 1px; background: var(--rule-strong); z-index: 2; }
  .bar-fill {
    position: absolute; top: 3px; bottom: 3px; border-radius: 2px; background: var(--c);
    transform: scaleX(0); transition: transform .7s var(--ease-out);
  }
  .bar-fill.neg { right: 50%; transform-origin: right; }
  .bar-fill.pos { left: 50%; transform-origin: left; }
  .bar-fill.abs { left: 0; transform-origin: left; }
  .reveal.in .bar-fill { transform: scaleX(1); }
  .bar-value { text-align: right; color: var(--muted); font: 600 10px/1.2 var(--mono); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .bar-value b { display: block; color: var(--ink); font-weight: 700; }
  .bar-value small { display: block; margin-top: 4px; color: var(--faint); font-size: 9.5px; }
  .bar-value.good b { color: var(--pine); }
  .bar-value.bad b { color: var(--warn); }
  .bar-axis { display: flex; justify-content: space-between; margin: 9px 124px 0 162px; color: var(--faint); font: 600 9.5px/1 var(--mono); }
  .chart-note { margin: 16px 0 0 !important; padding-top: 12px; border-top: 1px solid var(--rule); font-size: 11px !important; }
  .chart-note b { color: var(--ink); font-weight: 650; }

  .output-callout {
    display: flex; align-items: center; gap: 16px; margin: 22px 0 24px;
    padding: 16px 0; border-top: 1px solid var(--rule); border-bottom: 1px solid var(--rule);
  }
  .output-callout b {
    font: 600 clamp(38px, 4.3vw, 54px)/1 var(--display);
    color: var(--cinnabar-soft); letter-spacing: -.04em; font-variant-numeric: tabular-nums;
  }
  .output-callout span { color: var(--muted); font-size: 12.5px; line-height: 1.4; }
  .output-callout small { display: block; margin-top: 3px; color: var(--faint); font: 600 9.5px/1.3 var(--mono); }
  .anatomy { display: grid; gap: 14px; }
  .anatomy-row { display: grid; grid-template-columns: 70px minmax(0, 1fr) 126px; gap: 12px; align-items: center; }
  .anatomy-label { display: flex; align-items: center; gap: 6px; color: var(--muted); font: 600 10px/1 var(--mono); }
  .anatomy-label i { width: 6px; height: 6px; border-radius: 50%; background: var(--c); flex: 0 0 auto; }
  .anatomy-track { height: 10px; display: flex; border-radius: 2px; overflow: hidden; background: rgba(217, 232, 220, .06); }
  .anatomy-in { height: 100%; background: #3D6B55; transform-origin: left; transform: scaleX(0); transition: transform .7s var(--ease-out); }
  .anatomy-out { height: 100%; background: var(--cinnabar); transform-origin: left; transform: scaleX(0); transition: transform .7s var(--ease-out) .08s; }
  .reveal.in .anatomy-in, .reveal.in .anatomy-out { transform: scaleX(1); }
  .anatomy-total { text-align: right; color: var(--muted); font: 600 10px/1.2 var(--mono); font-variant-numeric: tabular-nums; }
  .anatomy-total b { color: var(--ink); font-weight: 700; }
  .anatomy-total small { display: block; margin-top: 3px; color: var(--faint); font-size: 9px; }
  .legend { display: flex; flex-wrap: wrap; gap: 14px; margin-top: 16px; color: var(--faint); font: 600 9.5px/1.3 var(--mono); }
  .legend span { display: inline-flex; align-items: center; gap: 6px; }
  .legend i { width: 7px; height: 7px; border-radius: 1px; display: inline-block; }

  .table-panel { margin-top: 48px; }
  .table-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 22px; flex-wrap: wrap; }
  .table-tools { display: flex; align-items: center; gap: 8px; }
  .select {
    appearance: none; cursor: pointer; border: 1px solid var(--rule); border-radius: 2px;
    background: transparent; color: var(--muted); padding: 7px 9px;
    font: 600 9.5px/1 var(--mono);
  }
  .select:hover { color: var(--ink); border-color: var(--rule-strong); }
  .table-wrap { overflow-x: auto; margin-top: 18px; }
  #table-note { margin: 14px 0 0 !important; padding-top: 10px; border-top: 1px solid var(--rule); }
  table { width: 100%; border-collapse: collapse; min-width: 780px; }
  th, td { padding: 10px 8px; border-bottom: 1px solid var(--rule); text-align: right; font-variant-numeric: tabular-nums; }
  th:first-child, td:first-child { text-align: left; }
  th {
    color: var(--faint); font: 700 10px/1.2 var(--mono); letter-spacing: .07em; text-transform: uppercase;
    border-bottom: 1px solid var(--rule-strong);
  }
  th small { display: block; margin-top: 3px; color: var(--faint); font: 600 9px/1 var(--mono); letter-spacing: .03em; text-transform: none; }
  td { color: var(--muted); font: 500 10.5px/1.25 var(--mono); }
  td b { color: var(--ink); font-weight: 650; }
  tbody tr:hover td { background: rgba(217, 232, 220, .025); }
  .task-cell { display: flex; flex-direction: column; gap: 2px; }
  .task-cell b { color: var(--ink); font-weight: 650; font-size: 11px; }
  .task-cell small { color: var(--faint); font: 600 9px/1.2 var(--mono); letter-spacing: .06em; text-transform: uppercase; }
  td.best b { color: var(--pine); }
  td.worst b { color: var(--faint); font-weight: 500; opacity: .82; }
  td.best b::after {
    content: ""; display: inline-block; width: 4px; height: 4px; margin-left: 4px;
    border-radius: 50%; background: var(--pine); vertical-align: 2px;
  }
  .delta { font-weight: 700; }
  .delta small { display: block; margin-top: 3px; color: var(--faint); font: 500 9px/1 var(--mono); }
  .delta.good { color: var(--pine); }
  .delta.bad { color: var(--warn); }
  .delta.flat { color: var(--faint); }

  .evidence-grid { display: grid; grid-template-columns: minmax(0, 1.1fr) minmax(0, .9fr); gap: 48px; align-items: start; }
  .task-bars { display: grid; gap: 0; margin-top: 18px; }
  .task-row {
    display: grid; grid-template-columns: 180px minmax(0, 1fr) 116px; gap: 12px; align-items: center;
    padding: 10px 0; border-bottom: 1px solid var(--rule);
  }
  .task-name { min-width: 0; }
  .task-name b { display: block; color: var(--ink); font-size: 11.5px; font-weight: 650; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .task-name small { display: block; margin-top: 3px; color: var(--faint); font: 600 9.5px/1.3 var(--mono); letter-spacing: .04em; }
  .task-track { height: 8px; border-radius: 2px; background: rgba(217, 232, 220, .06); overflow: hidden; }
  .task-fill {
    display: block; height: 100%; border-radius: 2px; background: var(--c);
    transform: scaleX(0); transform-origin: left; transition: transform .7s var(--ease-out);
  }
  .reveal.in .task-fill { transform: scaleX(1); }
  .task-val { text-align: right; color: var(--muted); font: 600 10px/1.2 var(--mono); font-variant-numeric: tabular-nums; }
  .task-val b { display: block; color: var(--pine); font-weight: 700; }
  .task-row.loss .task-val b { color: var(--warn); }
  .task-val small { display: block; margin-top: 3px; color: var(--faint); font-size: 9.5px; white-space: nowrap; }
  .insight { margin: 24px 0 0 !important; font-size: 14px !important; color: var(--ink-2) !important; }
  .insight b { color: var(--cinnabar-soft); }

  .pipeline {
    display: grid; grid-template-columns: repeat(6, minmax(0, 1fr));
    margin: 0 0 42px; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule);
  }
  .pipe-node { position: relative; padding: 16px 28px 16px 0; border-right: 1px solid var(--rule); min-width: 0; overflow-wrap: anywhere; }
  .pipe-node:last-child { border-right: 0; padding-right: 0; }
  .pipe-node::after {
    content: "→"; position: absolute; right: 8px; top: 16px;
    padding: 0; background: none; color: var(--accent); font: 500 12px/1 var(--mono);
  }
  .pipe-node:last-child::after { display: none; }
  .pipe-node .n { color: var(--cinnabar-soft); font: 600 9.5px/1 var(--mono); letter-spacing: .1em; }
  .pipe-node b { display: block; margin-top: 8px; color: var(--ink); font: 600 17px/1.1 var(--display); }
  .pipe-node span { display: block; margin-top: 5px; color: var(--faint); font-size: 10.5px; line-height: 1.35; }
  .loop-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 48px; }
  .loop-stats { display: grid; margin-top: 18px; }
  .loop-stat { display: grid; grid-template-columns: 100px 1fr; gap: 14px; align-items: baseline; padding: 11px 0; border-bottom: 1px solid var(--rule); }
  .loop-stat:last-child { border-bottom: 0; padding-bottom: 0; }
  .loop-stat b { color: var(--ink); font: 600 19px/1 var(--display); letter-spacing: -.02em; }
  .loop-stat span { color: var(--muted); font-size: 11.5px; line-height: 1.4; }
  .term { margin-top: 16px; border: 1px solid var(--rule); border-radius: 2px; background: var(--code-bg); padding: 13px 15px; }
  .term div { color: #A7BFB1; font: 500 10.5px/1.9 var(--mono); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .term b { color: var(--pine); font-weight: 600; }
  .term .prompt { color: var(--cinnabar-soft); }
  .language-row { display: grid; grid-template-columns: 1fr 1fr; gap: 48px; margin-top: 42px; padding-top: 26px; border-top: 1px solid var(--rule-strong); }
  .status-label { margin-bottom: 8px; color: var(--faint); font: 600 9.5px/1 var(--mono); letter-spacing: .1em; text-transform: uppercase; }
  .chips { display: flex; flex-wrap: wrap; gap: 5px; }
  .chip {
    padding: 5px 7px; border: 1px solid var(--rule); border-radius: 2px;
    color: var(--muted); background: transparent; font: 600 9.5px/1 var(--mono);
  }
  .chip.no { color: var(--faint); border-style: dashed; }

  .method-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 48px; }
  .method-grid .panel h3 { font-size: 22px; }
  .method-grid .panel-kicker .i { color: var(--accent); margin-right: 4px; vertical-align: -2px; }
  .method-grid .panel p { margin-bottom: 0; }
  .model-id { display: block; margin-top: 10px; color: var(--faint); font: 600 9.5px/1.4 var(--mono); overflow-wrap: anywhere; }
  .provenance { margin-top: 26px; color: var(--faint); font: 600 9.5px/1.6 var(--mono); letter-spacing: .02em; }
  .links { display: flex; flex-wrap: wrap; gap: 20px; margin-top: 26px; padding-top: 18px; border-top: 1px solid var(--rule); }
  .links a {
    display: inline-flex; align-items: center; gap: 6px; color: var(--ink); text-decoration: none;
    font: 600 10.5px/1 var(--mono); padding-bottom: 4px; border-bottom: 1px solid var(--rule-strong);
  }
  .links a:hover { color: var(--cinnabar-soft); border-color: var(--cinnabar); }

  .cta-band {
    width: min(var(--maxw), calc(100% - 48px)); margin: 96px auto 0;
    padding: 38px 0; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule);
    display: flex; align-items: center; justify-content: space-between; gap: 30px; flex-wrap: wrap;
  }
  .cta-band h2 { margin: 8px 0 0; max-width: 660px; font: 600 clamp(26px, 3vw, 36px)/1.1 var(--display); letter-spacing: -.03em; }
  .cta-actions { display: flex; flex-wrap: wrap; gap: 10px; }
  .foot {
    width: min(var(--maxw), calc(100% - 48px)); margin: 0 auto; padding: 22px 0 40px;
    display: flex; flex-wrap: wrap; justify-content: space-between; gap: 14px;
    color: var(--faint); font: 500 10px/1.6 var(--mono);
  }
  .foot a { color: var(--muted); text-decoration: none; }
  .foot a:hover { color: var(--ink); }
  .foot .mark-mini {
    display: inline-grid; place-items: center; width: 21px; height: 21px; margin-right: 8px;
    border: 1px solid var(--cinnabar); border-radius: 2px; color: var(--cinnabar-soft);
    vertical-align: middle; font: 500 12px/1 "Microsoft YaHei UI", var(--sans);
  }
  .foot-left { display: flex; align-items: center; }

  .reveal { opacity: 0; transform: translateY(14px); transition: opacity .56s var(--ease), transform .56s var(--ease); }
  .reveal.in { opacity: 1; transform: none; }
  .empty { color: var(--muted); padding: 18px 0; font-size: 12px; }

  @keyframes lineUp { from { opacity: 0; transform: translateY(26px); } to { opacity: 1; transform: none; } }
  @keyframes specimenIn { from { opacity: 0; transform: translateY(18px); } to { opacity: 1; transform: none; } }
  @keyframes scrollLine { 0% { left: -30%; } 70%, 100% { left: 110%; } }

  @media (min-width: 1100px) {
    .table-wrap { overflow: visible; }
    th { position: sticky; top: 72px; z-index: 2; background: var(--bg); }
  }
  @media (max-width: 1080px) {
    .nav { gap: 18px; }
    .hero-grid { grid-template-columns: minmax(0, 1fr) minmax(330px, .85fr); gap: 38px; }
    .ledger b { font-size: 26px; }
    .headline-grid, .bench-grid, .evidence-grid, .syntax-grid, .task-grid { grid-template-columns: 1fr; gap: 38px; }
    .deepseek-strip { grid-template-columns: auto minmax(0, 1fr); }
    .ds-facts { grid-column: 2; }
    .explain { border-left: 0; padding-left: 0; }
    .surfaces-grid { grid-template-columns: 1fr; }
    .surface-why { position: static; }
    .loop-grid, .language-row, .method-grid { grid-template-columns: 1fr 1fr; }
    .method-grid { gap: 38px; }
    .method-grid .panel:last-child { grid-column: 1 / -1; }
    .pipeline { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .pipe-node:nth-child(3)::after, .pipe-node:nth-child(6)::after { display: none; }
  }
  @media (max-width: 980px) {
    .nav { display: none; }
    .menu-btn { display: inline-grid; }
    .repo span { display: none; }
    .repo .i-sm { display: none; }
    .repo { padding: 8px; }
    .mobile-nav {
      position: absolute; left: 16px; right: 16px; top: 66px; z-index: 130;
      display: grid; gap: 2px; padding: 8px;
      background: var(--bg-2); border: 1px solid var(--rule-strong); border-radius: 3px;
      box-shadow: 0 24px 60px rgba(0, 0, 0, .45);
    }
    .mobile-nav[hidden] { display: none; }
    .mobile-nav a { padding: 11px 12px; color: var(--ink); text-decoration: none; font: 600 13px/1.2 var(--sans); border-radius: 2px; }
    .mobile-nav a:hover { background: rgba(217, 232, 220, .05); }
    .hero { min-height: 0; padding: 96px 0 66px; }
    .hero-grid { grid-template-columns: 1fr; gap: 44px; }
    .hero-ghost { display: none; }
    .intro { padding: 96px 18px 72px; }
    .intro-ghost { display: none; }
    .intro h1 { font-size: clamp(42px, 10.5vw, 64px); }
    .intro-sub { font-size: 15px; }
    .specimen { transform: none; max-width: 620px; animation-name: none; }
    .scroll-cue { display: none; }
    .kpis { grid-template-columns: 1fr 1fr; }
    .kpi:nth-child(2) { border-right: 0; }
    .kpi:nth-child(3), .kpi:nth-child(4) { border-top: 1px solid var(--rule); }
    .kpi:nth-child(3) { padding-top: 20px; }
    .section { padding-top: 74px; }
    .section-head { grid-template-columns: 1fr; gap: 14px; }
    .section-note { max-width: 620px; }
    .surface-tabs { grid-template-columns: 1fr 1fr; }
    .lang-options { grid-template-columns: 1fr; }
    .surface-tab:nth-child(2) { border-right: 0; }
    .surface-tab:nth-child(3), .surface-tab:nth-child(4) { border-top: 1px solid var(--rule); }
  }
  @media (max-width: 700px) {
    .wrap, .section, .cta-band, .foot { width: calc(100% - 32px); }
    .topbar { padding: 0 16px; gap: 12px; }
    .brand-word { font-size: 19px; }
    .deepseek-strip { grid-template-columns: 1fr; gap: 16px; }
    .ds-facts { grid-column: auto; }
    .intro { padding: 80px 16px 48px; }
    .intro-status { margin-bottom: 14px; }
    .intro-mark { width: 160px; margin-bottom: 20px; }
    .intro h1 { font-size: clamp(38px, 9.5vw, 50px); }
    html[lang="es"] .intro h1, html[lang="fr"] .intro h1 { font-size: clamp(34px, 8.4vw, 46px); }
    .intro-sub { margin-top: 16px; font-size: 14px; line-height: 1.55; }
    .intro-stats { margin-top: 20px; }
    .intro-stats div { padding: 10px 12px; }
    .intro-stats b { font-size: 23px; }
    .intro-badges { gap: 4px; margin-top: 18px; }
    .intro-cue { margin-top: 20px; }
    .lang-btn .lang-code { display: none; }
    .lang-btn, #sound-toggle, #amb-toggle { width: 32px; padding: 0; }
    .hero { padding-top: 104px; }
    .hero h1 { font-size: clamp(42px, 11vw, 56px); }
    .lede { font-size: 15px; }
    .ledger { grid-template-columns: 1fr 1fr; }
    .ledger div { padding: 13px 14px 13px 0; }
    .ledger div:nth-child(2) { border-right: 0; padding-right: 0; }
    .ledger div:nth-child(3), .ledger div:nth-child(4) { border-top: 1px solid var(--rule); }
    .spec-code { max-height: 190px; font-size: 10.5px; }
    .section h2 { font-size: clamp(30px, 9vw, 40px); }
    .kpis { grid-template-columns: 1fr; }
    .kpi { border-right: 0; padding-right: 0; }
    .kpi + .kpi { border-top: 1px solid var(--rule); }
    .duo-row { grid-template-columns: 76px minmax(0, 1fr) 104px; gap: 10px; }
    .surface-tabs { grid-template-columns: 1fr; }
    .surface-tab { border-right: 0; padding-right: 0; }
    .surface-tab + .surface-tab { border-top: 1px solid var(--rule); }
    .surface-tab[aria-selected="true"]::before { right: 0; }
    .bar-row { grid-template-columns: 108px minmax(0, 1fr) 86px; gap: 8px; }
    .bar-label small { display: none; }
    .bar-axis { margin-left: 116px; margin-right: 94px; }
    .anatomy-row { grid-template-columns: 58px minmax(0, 1fr) 104px; gap: 8px; }
    .task-row { grid-template-columns: 110px minmax(0, 1fr) 92px; gap: 8px; }
    .task-name small { display: none; }
    .pipeline { display: grid; grid-template-columns: 1fr 1fr; margin-right: 0; padding-right: 0; }
    .pipe-node { flex: none; }
    .pipeline .pipe-node::after { display: none; }
    .loop-grid, .language-row, .method-grid { grid-template-columns: 1fr; }
    .method-grid .panel:last-child { grid-column: auto; }
    .cta-band { align-items: flex-start; flex-direction: column; }
    .table-wrap { overflow: visible; }
    #task-table { min-width: 0; display: block; }
    #task-table thead { display: none; }
    #task-table tbody { display: block; }
    #task-table tr {
      display: grid; grid-template-columns: 1fr 1fr;
      gap: 10px 18px; padding: 12px 0; border-bottom: 1px solid var(--rule);
    }
    #task-table td { border: 0; padding: 0; text-align: left; display: block; }
    #task-table td:first-child { grid-column: 1 / -1; margin-bottom: 2px; }
    #task-table td.delta { grid-column: 1 / -1; padding-top: 8px; border-top: 1px solid var(--rule); }
    #task-table td:not(:first-child)::before {
      content: attr(data-label); display: block; margin-bottom: 4px;
      color: var(--faint); font: 600 9.5px/1 var(--mono); letter-spacing: .06em; text-transform: uppercase;
    }
    #task-table td b { font-size: 12px; }
    .foot { flex-direction: column; }
  }
  @media (max-width: 560px) {
    .specimen figcaption span:last-child { display: none; }
  }
  @media (max-width: 520px) {
    .intro-badges .badge:nth-child(n+3) { display: none; }
    .eyebrow-dim { display: none; }
    .hero-actions .btn { flex: 1 1 auto; }
    .ledger b { font-size: 23px; }
    .specimen figcaption { font-size: 9px; }
    .output-callout { align-items: flex-start; }
    .output-callout b { font-size: 40px; }
    .theme-note { display: none; }
  }
  @media (prefers-reduced-motion: reduce) {
    html { scroll-behavior: auto; }
    *, *::before, *::after { animation-duration: .01ms !important; animation-iteration-count: 1 !important; transition-duration: .01ms !important; }
    .reveal, .reveal.in { opacity: 1 !important; transform: none !important; }
    .duo-fill, .bar-fill, .anatomy-in, .anatomy-out, .task-fill { transform: scaleX(1) !important; }
    html.intro-ready .intro h1, html.intro-ready .intro-tag, html.intro-ready .intro-cue { animation-delay: 0s !important; }
    .intro-particles { display: none; }
  }

</style>
</head>
<body>
<noscript><style>.reveal{opacity:1!important;transform:none!important}.lang-gate{display:none!important}.intro-inner{opacity:1!important;transform:none!important}</style></noscript>
<a class="skip" href="#overview">Skip to the results</a>
<svg xmlns="http://www.w3.org/2000/svg" style="display:none" aria-hidden="true">
  <symbol id="i-arrow-right" viewBox="0 0 16 16"><path d="M2.5 8h10M9 4.5 12.5 8 9 11.5"/></symbol>
  <symbol id="i-arrow-down" viewBox="0 0 16 16"><path d="M8 2.5v10M4.5 9 8 12.5 11.5 9"/></symbol>
  <symbol id="i-arrow-up" viewBox="0 0 16 16"><path d="M4 12 12 4M6 4h6v6"/></symbol>
  <symbol id="i-copy" viewBox="0 0 16 16"><rect x="5.5" y="5.5" width="8" height="8" rx="1.5"/><path d="M10.5 5.5v-2a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2"/></symbol>
  <symbol id="i-check" viewBox="0 0 16 16"><path d="m2.5 8.5 3.5 3.5 7.5-8"/></symbol>
  <symbol id="i-play" viewBox="0 0 16 16"><path d="M5 3.2 12.5 8 5 12.8Z"/></symbol>
  <symbol id="i-download" viewBox="0 0 16 16"><path d="M8 2.5v8M4.8 7.3 8 10.5l3.2-3.2M3 13.5h10"/></symbol>
  <symbol id="i-sound" viewBox="0 0 16 16"><path d="M2.5 6h2L8 3.2v9.6L4.5 10h-2Z"/><path d="M10.5 5.8a3.2 3.2 0 0 1 0 4.4M12.3 4a5.8 5.8 0 0 1 0 8"/></symbol>
  <symbol id="i-waves" viewBox="0 0 16 16"><path d="M1.5 5.5c1.3-1.6 2.6-1.6 3.9 0s2.6 1.6 3.9 0 2.6-1.6 3.9 0"/><path d="M1.5 10c1.3-1.6 2.6-1.6 3.9 0s2.6 1.6 3.9 0 2.6-1.6 3.9 0"/></symbol>
  <symbol id="i-music" viewBox="0 0 16 16"><path d="M6 12.5V4.5l7-1.5v8"/><circle cx="4" cy="12.5" r="2"/><circle cx="11" cy="11" r="2"/></symbol>
  <symbol id="i-menu" viewBox="0 0 16 16"><path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11"/></symbol>
  <symbol id="i-close" viewBox="0 0 16 16"><path d="m4 4 8 8M12 4l-8 8"/></symbol>
  <symbol id="i-github" viewBox="0 0 16 16"><path fill="currentColor" stroke="none" d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z"/></symbol>
  <symbol id="i-globe" viewBox="0 0 16 16"><circle cx="8" cy="8" r="5.5"/><path d="M2.5 8h11M8 2.5c1.6 1.7 2.4 3.5 2.4 5.5S9.6 11.8 8 13.5C6.4 11.8 5.6 10 5.6 8S6.4 4.2 8 2.5Z"/></symbol>
  <symbol id="i-deepseek" viewBox="0 0 24 24"><path fill="currentColor" stroke="none" d="M23.748 4.651c-.254-.124-.364.113-.512.233-.051.04-.094.09-.137.137-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.155-.708-.311-.955-.65-.172-.24-.219-.509-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.094.172.187.129.323-.082.28-.18.553-.266.833-.055.179-.137.218-.328.14a5.5 5.5 0 0 1-1.737-1.179c-.857-.828-1.631-1.743-2.597-2.46a12 12 0 0 0-.689-.47c-.985-.957.13-1.743.387-1.836.27-.098.094-.433-.778-.428-.872.003-1.67.295-2.687.685a3 3 0 0 1-.465.136 9.6 9.6 0 0 0-2.883-.101c-1.885.21-3.39 1.1-4.497 2.622C.082 8.776-.231 10.854.152 13.02c.403 2.284 1.568 4.175 3.36 5.653 1.857 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.132-.284 4.994-1.86.47.234.962.328 1.78.398.629.058 1.235-.031 1.705-.129.735-.155.684-.836.418-.961-2.155-1.004-1.682-.595-2.112-.926 1.095-1.295 2.768-3.598 3.284-6.733.05-.346.115-.834.108-1.114-.004-.171.035-.238.23-.257a4.2 4.2 0 0 0 1.545-.475c1.397-.763 1.96-2.016 2.093-3.517.02-.23-.004-.467-.247-.588M11.58 18.168c-2.088-1.642-3.101-2.183-3.52-2.16-.39.024-.32.472-.234.763.09.288.207.487.371.74.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.168-1.361-.801-2.5-1.86-3.301-3.306-.775-1.393-1.225-2.888-1.299-4.482-.02-.385.094-.522.477-.592a4.7 4.7 0 0 1 1.53-.038c2.131.311 3.946 1.264 5.467 2.774.868.86 1.525 1.887 2.202 2.89.72 1.066 1.494 2.082 2.48 2.915.348.291.626.513.892.677-.802.09-2.14.109-3.055-.615zm1.001-6.44a.306.306 0 0 1 .415-.287.3.3 0 0 1 .113.074.3.3 0 0 1 .086.214c0 .17-.136.307-.308.307a.303.303 0 0 1-.306-.307m3.11 1.596c-.2.081-.4.151-.591.16a1.25 1.25 0 0 1-.798-.254c-.274-.23-.47-.358-.551-.758a1.7 1.7 0 0 1 .015-.588c.07-.327-.007-.537-.238-.727-.188-.156-.426-.199-.689-.199a.6.6 0 0 1-.254-.078.253.253 0 0 1-.114-.358 1 1 0 0 1 .192-.21c.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.392.451.462.576.685.915.176.264.336.536.446.848.066.194-.02.353-.25.45"/></symbol>
  <symbol id="i-bolt" viewBox="0 0 16 16"><path d="M8.8 1.5 3.2 9h3.9l-1 5.5L13 7H9.1l-.3-5.5Z"/></symbol>
  <symbol id="i-cube" viewBox="0 0 16 16"><path d="m8 2 5 2.8v6.4L8 14l-5-2.8V4.8L8 2Z"/><path d="M3 4.8 8 7.6l5-2.8M8 7.6V14"/></symbol>
  <symbol id="i-terminal" viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="m4.6 6 1.8 1.8-1.8 1.8M8.4 9.8h3"/></symbol>
  <symbol id="i-token" viewBox="0 0 16 16"><circle cx="8" cy="8" r="5.5"/><path d="M5.4 6.2h5.2M8 4.5v7"/></symbol>
  <symbol id="i-spark" viewBox="0 0 16 16"><path d="M8 1.5 9.5 6l4.5 1.5L9.5 9 8 13.5 6.5 9 2 7.5 6.5 6 8 1.5Z"/></symbol>
</svg>
<div class="page-texture" aria-hidden="true"></div>
<div class="progress" aria-hidden="true"><i id="progress-bar"></i></div>
<div class="lang-gate" id="lang-gate" role="dialog" aria-modal="true" aria-labelledby="lang-title">
  <div class="lang-panel">
    <button class="icon-btn lang-close" id="lang-close" type="button" aria-label="Close language picker"><svg class="i" aria-hidden="true"><use href="#i-close"/></svg></button>
    <div class="lang-mark"><svg class="i" aria-hidden="true"><use href="#i-globe"/></svg></div>
    <p class="kicker"><span>XUAN</span> · 玄</p>
    <h1 id="lang-title">Choose your language</h1>
    <p class="lang-sub">A benchmark for DeepSeek subagents, in four languages.</p>
    <div class="lang-options" role="group" aria-labelledby="lang-title">
      <button class="lang-option" type="button" data-lang="en" lang="en"><span class="lang-code">EN</span><b>English</b><small>Continue in English</small></button>
      <button class="lang-option" type="button" data-lang="es" lang="es"><span class="lang-code">ES</span><b>Español</b><small>Continuar en español</small></button>
      <button class="lang-option" type="button" data-lang="fr" lang="fr"><span class="lang-code">FR</span><b>Français</b><small>Continuer en français</small></button>
      <button class="lang-option" type="button" data-lang="zh" lang="zh-Hans"><span class="lang-code">中</span><b>中文</b><small>继续使用中文</small></button>
    </div>
    <p class="lang-hint">You can change this later from the globe button.</p>
  </div>
</div>
<header class="topbar" id="topbar">
  <a class="brand" href="#top" aria-label="Xuan home"><span class="brand-mark">玄</span><span class="brand-word">Xuan</span></a>
  <nav class="nav" aria-label="Sections">
    <a href="#hero" data-section="hero">Summary</a>
    <a href="#surfaces" data-section="surfaces">Surfaces</a>
    <a href="#syntax" data-section="syntax">Syntax</a>
    <a href="#benchmark" data-section="benchmark">Results</a>
    <a href="#evidence" data-section="evidence">Where it pays</a>
    <a href="#loop" data-section="loop">How it works</a>
    <a href="#method" data-section="method">Method</a>
  </nav>
  <div class="top-actions">
    <button class="icon-btn lang-btn" id="lang-btn" type="button" aria-label="Change language" title="Change language"><svg class="i" aria-hidden="true"><use href="#i-globe"/></svg></button>
    <button class="icon-btn" id="sound-toggle" type="button" aria-pressed="false" aria-label="Enable interface sound" title="Sound off"><svg class="i" aria-hidden="true"><use href="#i-sound"/></svg></button>
    <button class="icon-btn" id="amb-toggle" type="button" aria-pressed="false" aria-label="Enable music" title="Music off" disabled><svg class="i" aria-hidden="true"><use href="#i-music"/></svg></button>
    <a class="repo" href="https://github.com/crz-dev/xuan" target="_blank" rel="noopener" aria-label="Xuan on GitHub"><svg class="i" aria-hidden="true"><use href="#i-github"/></svg><span>GitHub</span><svg class="i i-sm" aria-hidden="true"><use href="#i-arrow-up"/></svg></a>
    <button class="icon-btn menu-btn" id="menu-btn" type="button" aria-expanded="false" aria-controls="mobile-nav" aria-label="Open sections menu"><svg class="i" aria-hidden="true"><use id="menu-icon" href="#i-menu"/></svg></button>
  </div>
  <nav class="mobile-nav" id="mobile-nav" aria-label="Sections" hidden>
    <a href="#hero" data-section="hero">Summary</a>
    <a href="#surfaces" data-section="surfaces">Surfaces</a>
    <a href="#syntax" data-section="syntax">Syntax</a>
    <a href="#benchmark" data-section="benchmark">Results</a>
    <a href="#evidence" data-section="evidence">Where it pays</a>
    <a href="#loop" data-section="loop">How it works</a>
    <a href="#method" data-section="method">Method</a>
  </nav>
</header>

<main id="top">
  <section class="intro" id="intro">
    <span class="intro-ghost" aria-hidden="true">玄</span>
    <div class="wrap intro-inner">
      <div class="intro-mark">
        <span class="intro-ring" aria-hidden="true"></span>
        <div class="intro-particles" aria-hidden="true">
          <span style="--a:0deg;--d:145px;--delay:.62s"><svg class="i"><use href="#i-deepseek"/></svg></span>
          <span style="--a:45deg;--d:168px;--delay:.74s"><svg class="i"><use href="#i-deepseek"/></svg></span>
          <span style="--a:90deg;--d:132px;--delay:.58s"><svg class="i"><use href="#i-deepseek"/></svg></span>
          <span style="--a:135deg;--d:176px;--delay:.82s"><svg class="i"><use href="#i-deepseek"/></svg></span>
          <span style="--a:180deg;--d:150px;--delay:.66s"><svg class="i"><use href="#i-deepseek"/></svg></span>
          <span style="--a:225deg;--d:160px;--delay:.9s"><svg class="i"><use href="#i-deepseek"/></svg></span>
          <span style="--a:270deg;--d:138px;--delay:.6s"><svg class="i"><use href="#i-deepseek"/></svg></span>
          <span style="--a:315deg;--d:172px;--delay:.78s"><svg class="i"><use href="#i-deepseek"/></svg></span>
        </div>
      </div>
      <h1>Fewer tokens.<br><span class="intro-accent">Real Rust.</span></h1>
      <p class="intro-tag">A language for DeepSeek subagents.</p>
      <a class="intro-cue" href="#hero"><span>Scroll to the summary</span><i aria-hidden="true"></i></a>
    </div>
  </section>

  <section class="hero" id="hero">
    <span class="hero-ghost" aria-hidden="true">玄</span>
    <div class="wrap hero-grid">
      <div class="hero-main">
        <p class="eyebrow"><span class="eyebrow-dot"></span>XUAN · 玄 <span class="eyebrow-dim" id="hero-eyebrow-dim">/ a language for DeepSeek subagents</span></p>
        <h1><span class="line"><span>A smaller language for</span></span><span class="line"><span><em>DeepSeek subagents</em>.</span></span></h1>
        <p class="lede" id="hero-lede">Xuan keeps Rust's safety, readable output and raw speed, but collapses the agent loop: one file, no Cargo, far fewer output tokens. In the 24-task run, Chinese Xuan used <strong class="hl">11.4% fewer tokens</strong> than native Rust overall, while Rust wrote <strong class="hl">200% more output</strong>. On the heaviest task, Xuan wrote <strong class="hl">23× less output</strong>.</p>
        <div class="hero-badges">
          <span class="badge"><svg class="i" aria-hidden="true"><use href="#i-deepseek"/></svg>tuned for DeepSeek subagents</span>
          <span class="badge"><svg class="i" aria-hidden="true"><use href="#i-cube"/></svg>one file</span>
          <span class="badge"><svg class="i" aria-hidden="true"><use href="#i-check"/></svg>type-checked</span>
          <span class="badge"><svg class="i" aria-hidden="true"><use href="#i-terminal"/></svg>cached rustc</span>
        </div>
        <div class="ledger" aria-label="Chinese Xuan versus Rust">
          <div><b id="hero-output">3.0×</b><span>less output</span></div>
          <div><b id="hero-peak">23×</b><span>peak less output</span></div>
          <div><b id="hero-tokens">−11.4%</b><span>tokens / run</span></div>
          <div><b id="hero-cost">−33.4%</b><span>cost / success</span></div>
        </div>
        <div class="hero-actions">
          <a class="btn btn-primary" href="#benchmark">Read the benchmark <svg class="i" aria-hidden="true"><use href="#i-arrow-down"/></svg></a>
          <a class="btn" href="https://github.com/crz-dev/xuan" target="_blank" rel="noopener"><svg class="i" aria-hidden="true"><use href="#i-github"/></svg> Source</a>
        </div>
        <p class="hero-meta"><svg class="i" aria-hidden="true"><use href="#i-deepseek"/></svg><span id="hero-meta">93.8% first-try · 24 tasks · 2 seeds · 19 from scratch</span></p>
      </div>
      <figure class="specimen" aria-label="An eight-line Chinese Xuan sample excerpt and the full program's output">
        <figcaption><span class="code-dots" aria-hidden="true"><i></i><i></i><i></i></span><span>pair.zh.xn</span><span>8-line excerpt</span></figcaption>
        <pre class="spec-code" id="hero-code" tabindex="0" lang="zh-Hans"></pre>
        <div class="spec-foot"><span>pair.zh.xn → pair.rs</span><b>full · 10 / 4</b></div>
      </figure>
    </div>
    <a class="scroll-cue" href="#overview"><span>02 — the measured run</span><i aria-hidden="true"></i></a>
  </section>

  <section class="section" id="overview">
    <div class="section-head reveal">
      <div>
        <p class="kicker"><span>02</span> Measured</p>
        <h2>One run, and its limits.</h2>
      </div>
      <p class="section-note" id="overview-note">A DeepSeek subagent run, thinking off, temperature 0. 24 tasks × 2 seeds × 4 surfaces. <span id="count-scratch">19</span> implement tasks start from scratch; <span id="count-debug">3</span> debug and <span id="count-modify">2</span> modify tasks start from the same broken source. Chinese is tuned; English and hybrid are untuned controls; Rust is the baseline.</p>
    </div>
    <div class="kpis reveal" id="kpis"></div>
    <div class="headline-grid">
      <article class="panel reveal feature">
        <div class="feature-top">
          <div>
            <p class="panel-kicker" id="headline-kicker">24 tasks · tokens per run</p>
            <h3 id="headline-copy">Chinese Xuan writes fewer output tokens than Rust.</h3>
          </div>
          <span class="stamp">2 seeds</span>
        </div>
        <p id="headline-note"></p>
        <div class="duo-bars" id="core-bars"></div>
        <p class="feature-note" id="headline-foot"></p>
      </article>
      <aside class="panel explain reveal">
        <p class="panel-kicker">Why the output matters</p>
        <h3>Output is the expensive part.</h3>
        <p>The longer the program, the more of the bill is written token by token. Xuan keeps generated source short, and shorter source means fewer repair turns. On a 4,000-token task, the fixed prompt premium is noise; on a 900-token task, it is the whole result.</p>
        <dl class="stat-list">
          <div><dt>Output / run</dt><dd><b id="overview-output-zh">99</b> vs <span id="overview-output-rust">296</span></dd></div>
          <div><dt>Input / run</dt><dd><b id="overview-input-zh">1,077</b> vs <span id="overview-input-rust">1,031</span></dd></div>
          <div><dt>Generation / run</dt><dd><b id="overview-gen-zh">4.24s</b> vs <span id="overview-gen-rust">5.25s</span></dd></div>
        </dl>
        <p class="small muted">Cost is estimated from list prices, not a bill.</p>
      </aside>
    </div>
    <aside class="deepseek-strip reveal">
      <div class="ds-icon"><svg class="i" aria-hidden="true"><use href="#i-deepseek"/></svg></div>
      <div class="ds-copy">
        <p class="panel-kicker">The agent loop</p>
        <h3>Built for DeepSeek subagents.</h3>
        <p>Chinese keywords, a compact grammar card, and a check/run loop with no project setup. Everything here is measured in a DeepSeek subagent run — not assumed.</p>
      </div>
      <div class="ds-facts">
        <div><b>1 file</b><span>no Cargo</span></div>
        <div><b>&lt;10 ms</b><span>check + codegen</span></div>
        <div><b>2.2×</b><span>less output without the outlier</span></div>
      </div>
    </aside>
  </section>

  <section class="section" id="surfaces">
    <div class="section-head reveal">
      <div>
        <p class="kicker"><span>03</span> Surfaces</p>
        <h2>Same program, four surfaces.</h2>
      </div>
      <p class="section-note">One lexer, one checker, one IR, one Rust backend. Only keywords and type spellings change; Chinese gets the tuned grammar card.</p>
    </div>
    <div class="surface-tabs reveal" role="tablist" aria-label="Language surfaces" id="surface-tabs"></div>
    <div class="surfaces-grid">
      <article class="panel code-panel reveal" id="example-code-panel" role="tabpanel">
        <div class="code-top">
          <span class="code-file" id="code-file"></span>
          <span class="code-role" id="code-role"></span>
          <div class="code-actions">
            <button class="ghost-btn" id="copy-code" type="button" aria-live="polite"><svg class="i" aria-hidden="true"><use href="#i-copy"/></svg><span>Copy</span></button>
          </div>
        </div>
        <pre class="code" id="example-code" tabindex="0"></pre>
        <div class="runbar">
          <button class="run-btn" id="run-sample" type="button"><svg class="i" aria-hidden="true"><use href="#i-play"/></svg>Show output</button>
          <span class="run-note" id="run-note">pre-recorded output, not a benchmark run</span>
        </div>
        <div class="sample-output" id="sample-output" aria-live="polite"></div>
      </article>
      <aside class="surface-why reveal">
        <p class="panel-kicker">What changes</p>
        <h3 id="surface-title">中文 <span class="role">Chinese · tuned</span></h3>
        <p id="surface-copy">AI-first. Short keywords and compact types, tuned for this model.</p>
        <p class="diff-label" id="diff-label">Rust → Chinese</p>
        <div class="diff-strip" id="diff-strip" aria-label="Keyword differences"></div>
        <div class="surface-facts">
          <div><span>Same compiler</span><b>lex → check → IR → Rust</b></div>
        </div>
        <p class="small muted">The sample is illustrative; benchmark numbers come from the 24-task suite.</p>
      </aside>
    </div>
  </section>

  <section class="section" id="syntax">
    <div class="section-head reveal">
      <div>
        <p class="kicker"><span>04</span> Syntax</p>
        <h2>Why Chinese symbols?</h2>
      </div>
      <p class="section-note">Not decoration. Chinese keywords and types are shorter spellings for the same typed constructs, and DeepSeek already knows the concepts.</p>
    </div>
    <div class="syntax-grid">
      <article class="panel reveal">
        <p class="panel-kicker">The surface</p>
        <h3>One glyph, one keyword.</h3>
        <p>The grammar card binds five common keywords and three types. The lexer accepts them; the checker and Rust backend see the same AST.</p>
        <div class="keyword-map">
          <div><b lang="zh-Hans">函</b><span>fn</span><i>function</i></div>
          <div><b lang="zh-Hans">构</b><span>struct</span><i>struct</i></div>
          <div><b lang="zh-Hans">设</b><span>let mut</span><i>local</i></div>
          <div><b lang="zh-Hans">逐</b><span>for</span><i>loop</i></div>
          <div><b lang="zh-Hans">印</b><span>print</span><i>output</i></div>
        </div>
        <p class="small muted">Types: 整 · int, 串 · string, 布 · bool. The emitted Rust is unchanged.</p>
      </article>
      <article class="panel reveal">
        <p class="panel-kicker">The payoff</p>
        <h3>Shorter surface, same semantics.</h3>
        <p>On output-heavy tasks the density compounds: Xuan writes less source, so the model spends fewer tokens getting to the same result.</p>
        <div class="syntax-stats">
          <div><b>1,180</b><span>Xuan tokens/run</span></div>
          <div><b>4,852</b><span>Rust tokens/run</span></div>
          <div><b>−75.7%</b><span>on time_window</span></div>
        </div>
        <p class="small muted">Same task, same output. The comparison below is the actual model output.</p>
      </article>
    </div>
    <article class="panel task-panel reveal">
      <div class="panel-head">
        <div>
          <p class="panel-kicker" id="cmp-kicker">Biggest gap · time_window</p>
          <h3>8 lines vs 74.</h3>
          <p>Xuan calls builtins; Rust implements the UTC conversion and offset formatting by hand.</p>
        </div>
        <span class="stamp" id="cmp-stamp">Rust 2 attempts · Xuan 1</span>
      </div>
      <div class="task-grid">
        <div class="task-code">
          <div class="task-code-head"><span class="lang">Xuan</span><span id="cmp-zh-meta">8 lines · 1,180 tok/run</span></div>
          <pre class="task-pre" id="cmp-zh-code" tabindex="0"></pre>
        </div>
        <div class="task-code">
          <div class="task-code-head"><span class="lang">Rust</span><span id="cmp-rust-meta">74 lines · 4,852 tok/run</span></div>
          <pre class="task-pre" id="cmp-rust-code" tabindex="0"></pre>
        </div>
      </div>
      <p class="small muted" id="cmp-note">Both passed. Rust needed a second attempt; the totals include both.</p>
    </article>
  </section>

  <section class="section" id="benchmark">
    <div class="section-head reveal">
      <div>
        <p class="kicker"><span>05</span> Results</p>
        <h2>Where the tokens go.</h2>
      </div>
      <p class="section-note">Tokens are prompt plus generated source. Cost is estimated from DeepSeek off-peak list prices, not a bill. Wall time includes <code>rustc</code> and OpenCode startup.</p>
    </div>
    <div class="bench-grid">
      <article class="panel reveal">
        <div class="panel-head">
          <div>
            <p class="panel-kicker" id="surface-kicker">tokens per run · 24 tasks</p>
            <h3>Surface comparison</h3>
          </div>
          <div class="chart-tools">
            <div class="seg" id="metric-seg" role="group" aria-label="Chart metric">
              <button type="button" data-metric="tokens" class="on" aria-pressed="true">Tokens</button>
              <button type="button" data-metric="cost" aria-pressed="false">Cost</button>
              <button type="button" data-metric="time" aria-pressed="false">Wall time</button>
            </div>
            <button class="ghost-btn" id="view-toggle" type="button" aria-pressed="false">Show absolute</button>
          </div>
        </div>
        <p id="surface-sub" class="small">Change versus Rust. Left is fewer.</p>
        <div class="bars" id="surface-bars"></div>
        <div class="bar-axis" id="surface-axis"></div>
        <p class="chart-note" id="coverage-note"></p>
      </article>
      <article class="panel reveal">
        <p class="panel-kicker">Token anatomy</p>
        <h3>Input vs output</h3>
        <p>Input is the prompt, plus a grammar card for Xuan; output is generated source. Reasoning is off.</p>
        <div class="output-callout">
          <b id="output-ratio">3.0×</b>
          <span>fewer output tokens than Rust<small id="output-compare">99 vs 296 per run</small></span>
        </div>
        <div class="anatomy" id="anatomy"></div>
        <div class="legend">
          <span><i style="background:#3D6B55"></i> input · prompt</span>
          <span><i style="background:var(--cinnabar)"></i> output · generated source</span>
        </div>
      </article>
    </div>
    <article class="panel table-panel reveal">
      <div class="table-head">
        <div>
          <p class="panel-kicker" id="table-kicker">24 tasks · tokens per run</p>
          <h3>Every task, four surfaces.</h3>
          <p>Lowest value in each row is highlighted; the highest is dimmed. Δ is Chinese minus Rust; negative means Chinese used fewer tokens.</p>
        </div>
        <div class="table-tools">
          <label class="sr-only" for="table-sort">Sort tasks</label>
          <select class="select" id="table-sort">
            <option value="savings">Biggest savings</option>
            <option value="az">Task A–Z</option>
          </select>
          <span class="stamp" id="table-stamp">24 tasks</span>
        </div>
      </div>
      <div class="table-wrap">
        <table id="task-table" role="table"></table>
      </div>
      <p class="small muted" id="table-note"></p>
    </article>
  </section>

  <section class="section" id="evidence">
    <div class="section-head reveal">
      <div>
        <p class="kicker"><span>06</span> Where it pays</p>
        <h2>Output-heavy tasks save. Most short ones don’t.</h2>
      </div>
      <p class="section-note">The gap scales with generated code: −76% total tokens on time_window, −58% on json_config, −48% on closure_stats. On short programs a fixed card premium or one retry can erase it. Xuan is cheaper on 9 of 24 tasks.</p>
    </div>
    <div class="evidence-grid">
      <article class="panel reveal">
        <div class="panel-head">
          <div>
            <p class="panel-kicker">Chinese vs Rust · tokens per run</p>
            <h3>Biggest wins</h3>
          </div>
          <span class="stamp" id="win-stamp">Top 4 of 9 wins</span>
        </div>
        <div class="task-bars" id="task-wins"></div>
        <p class="small" id="win-note"></p>
      </article>
      <article class="panel reveal">
        <p class="panel-kicker">Reality check</p>
        <h3>Where Rust is cheaper.</h3>
        <div class="task-bars" id="task-losses"></div>
        <p class="small" id="loss-note">A retry can cost more than the source saved.</p>
        <p class="insight">The aggregate win comes from the output-heavy tasks above — not from being cheaper on every task.</p>
      </article>
    </div>
  </section>

  <section class="section" id="loop">
    <div class="section-head reveal">
      <div>
        <p class="kicker"><span>07</span> How it works</p>
        <h2>One file in, a binary out.</h2>
      </div>
      <p class="section-note">Xuan is a front end for small programs, not a replacement for Rust on large systems. It removes the setup between a prompt and a result.</p>
    </div>
    <div class="pipeline reveal" aria-label="Compilation pipeline">
      <div class="pipe-node"><span class="n">01</span><b>.xn source</b><span>one file, no manifest</span></div>
      <div class="pipe-node"><span class="n">02</span><b>lex + parse</b><span>English, Chinese, hybrid</span></div>
      <div class="pipe-node"><span class="n">03</span><b>type check</b><span>names, types, arity</span></div>
      <div class="pipe-node"><span class="n">04</span><b>canonical IR</b><span>typed S-expression</span></div>
      <div class="pipe-node"><span class="n">05</span><b>Rust</b><span>readable output</span></div>
      <div class="pipe-node"><span class="n">06</span><b>rustc</b><span>cached by source hash</span></div>
    </div>
    <div class="loop-grid">
      <article class="panel reveal">
        <p class="panel-kicker">Agent loop</p>
        <h3>No Cargo step between prompt and binary.</h3>
        <div class="loop-stats">
          <div class="loop-stat"><b>&lt;10 ms</b><span>parse, check and codegen on these programs</span></div>
          <div class="loop-stat"><b>0.3–0.4 s</b><span>fresh program through <code>rustc</code></span></div>
          <div class="loop-stat"><b>0.1–0.2 s</b><span>cached re-run of unchanged source</span></div>
        </div>
        <p class="small" style="margin:16px 0 0">No manifest, no Cargo, no borrow-checker detour just to print a list.</p>
      </article>
      <article class="panel reveal">
        <p class="panel-kicker">Use with an agent</p>
        <h3>Three commands, one card.</h3>
        <p>The model reads a compact grammar card, writes one file, then checks or runs it. A cached run is a process spawn, not a rebuild.</p>
        <div class="term">
          <div><span class="prompt">$</span> <b>xuan prompt</b></div>
          <div><span class="prompt">$</span> xuan check prog.xn --json</div>
          <div><span class="prompt">$</span> xuan run prog.xn --json</div>
        </div>
        <p class="small" style="margin:12px 0 0">On failure, <code>xuan check prog.xn --json</code> returns <code>{line,col,message,hint}</code>. The repair loop stays small.</p>
      </article>
    </div>
    <div class="language-row reveal">
      <div>
        <div class="status-label">Works today</div>
        <div class="chips">
          <span class="chip">lists</span><span class="chip">structs</span><span class="chip">maps</span>
          <span class="chip">enums / match</span><span class="chip">generics</span><span class="chip">traits</span>
          <span class="chip">closures</span><span class="chip">methods</span><span class="chip">JSON</span>
          <span class="chip">time</span><span class="chip">imports</span><span class="chip">stdin / files</span>
        </div>
      </div>
      <div>
        <div class="status-label">Not the goal</div>
        <div class="chips">
          <span class="chip no">borrow-checker training</span><span class="chip no">large systems</span>
          <span class="chip no">a Cargo replacement</span><span class="chip no">zero-cost claims</span>
        </div>
      </div>
    </div>
  </section>

  <section class="section" id="method">
    <div class="section-head reveal">
      <div>
        <p class="kicker"><span>08</span> Method</p>
        <h2>How to read this number.</h2>
      </div>
      <p class="section-note">One model, one 24-task suite, two seeds. “Tuned for DeepSeek” means the Chinese keywords and compact card were tuned against V4.1 Flash; it does not prove the same gap on another model. Treat it as a measured signal, not a law.</p>
    </div>
    <div class="method-grid">
      <article class="panel reveal">
        <p class="panel-kicker"><svg class="i" aria-hidden="true"><use href="#i-deepseek"/></svg> Model · DeepSeek</p>
        <h3 id="meta-model">DeepSeek V4.1 Flash</h3>
        <p>Thinking off, tools off, temperature 0. The task and grammar card are attached as files; the model cannot read the repository.</p>
        <span class="model-id" id="meta-model-id">opencode-go/deepseek-v4.1-flash#no-think</span>
      </article>
      <article class="panel reveal">
        <p class="panel-kicker">Run</p>
        <h3 id="meta-run">24 tasks · 2 seeds · 4 surfaces</h3>
        <p><span id="meta-runs">192 runs</span> total. <span id="run-scratch">19</span> implement tasks start from scratch; <span id="run-debug">3</span> debug and <span id="run-modify">2</span> modify tasks share a broken starting file. No solution skeletons. Chinese uses a compact card; English and hybrid use generic cards; Rust uses a standard single-file prompt.</p>
      </article>
      <article class="panel reveal">
        <p class="panel-kicker">Caveat</p>
        <h3>Small suite, one model.</h3>
        <p id="caveat-copy"></p>
      </article>
    </div>
    <p class="provenance">Source: <code>docs/benchmarks/v0.3-four-surfaces.jsonl</code> · <span id="prov-summary">192 runs · 24 tasks × 2 seeds × 4 surfaces</span> · generated <span id="generated">n/a</span></p>
    <div class="links reveal">
      <a href="https://github.com/crz-dev/xuan" target="_blank" rel="noopener"><svg class="i" aria-hidden="true"><use href="#i-github"/></svg>GitHub</a>
      <a href="https://github.com/crz-dev/xuan/blob/main/README.md" target="_blank" rel="noopener">README <svg class="i i-sm" aria-hidden="true"><use href="#i-arrow-up"/></svg></a>
      <a href="https://github.com/crz-dev/xuan/blob/main/docs/RESULTS.md" target="_blank" rel="noopener">Full results <svg class="i i-sm" aria-hidden="true"><use href="#i-arrow-up"/></svg></a>
      <a href="https://github.com/crz-dev/xuan/blob/main/docs/SPEC.md" target="_blank" rel="noopener">Language spec <svg class="i i-sm" aria-hidden="true"><use href="#i-arrow-up"/></svg></a>
      <a href="https://github.com/crz-dev/xuan/blob/main/docs/benchmarks/v0.3-four-surfaces.jsonl" target="_blank" rel="noopener">Raw JSONL <svg class="i i-sm" aria-hidden="true"><use href="#i-arrow-up"/></svg></a>
      <a id="download" download="xuan-benchmark.json" href="#"><svg class="i" aria-hidden="true"><use href="#i-download"/></svg>Download data</a>
    </div>
  </section>

  <section class="cta-band">
    <div>
      <p class="kicker"><span>↗</span> Open source</p>
      <h2>Small enough to read. Fast enough to loop.</h2>
    </div>
    <div class="cta-actions">
      <a class="btn btn-primary" href="https://github.com/crz-dev/xuan" target="_blank" rel="noopener"><svg class="i" aria-hidden="true"><use href="#i-github"/></svg>Star on GitHub</a>
      <a class="btn" href="https://github.com/crz-dev/xuan/blob/main/docs/RESULTS.md" target="_blank" rel="noopener">Read the full results <svg class="i" aria-hidden="true"><use href="#i-arrow-right"/></svg></a>
    </div>
  </section>
</main>

<footer class="foot">
  <span class="foot-left"><span class="mark-mini">玄</span>Xuan · a small language that compiles to readable Rust · built for DeepSeek subagents</span>
  <span>Generated <span id="generated-foot">n/a</span> · <span id="footer-runs">192</span> runs embedded · self-contained page</span>
</footer>

<script id="xuan-data" type="application/json">__XUAN_DATA__</script>

<script>
let META = {};
try {
  META = JSON.parse(document.getElementById("xuan-data").textContent);
} catch (err) {
  document.documentElement.classList.add("data-error");
}
const DATA = META.records || [];
const V = {
  zh: { label: "中文", name: "Chinese", role: "AI-first · tuned", note: "tuned", c: "#65B891" },
  en: { label: "English", name: "English", role: "Human-first · untuned", note: "untuned control", c: "#A7D8C2" },
  hy: { label: "Hybrid", name: "Hybrid", role: "Mixed · untuned", note: "untuned control", c: "#4F8A6D" },
  rust: { label: "Rust", name: "Rust", role: "Baseline", note: "plain single file", c: "#7E9586" }
};
const COPY = {
  zh: "AI-first. Short keywords and compact types, tuned for this model.",
  en: "Human-first. Familiar Rust-shaped keywords; untuned control.",
  hy: "Mixed. English structure with Chinese types; untuned control.",
  rust: "Baseline. Plain single-file Rust, same spec, no skeleton."
};
const vmeta = v => V[v] || { label: v, name: v, role: "", note: "", c: "#7E9586" };
const ALL_TASKS = [...new Set(DATA.map(r => r.task))].sort();
const VARIANTS = [...new Set(DATA.map(r => r.variant))];
const $ = s => document.querySelector(s);
const $$ = s => [...document.querySelectorAll(s)];
const esc = s => String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" }[c]));
const escCode = s => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const int = n => n == null || !isFinite(n) ? "n/a" : Math.round(n).toLocaleString();
const money = n => n == null || !isFinite(n) ? "n/a" : "$" + Number(n).toFixed(6);
const ms = n => n == null || !isFinite(n) ? "n/a" : (n / 1000).toFixed(2) + "s";
const pct1 = n => n == null || !isFinite(n) ? "n/a" : dec(n * 100) + "%";
const signed1 = n => n == null || !isFinite(n) ? "n/a" : (n > 0 ? "+" : n < 0 ? "−" : "") + dec(Math.abs(n)) + "%";
const ratioText = n => n == null || !isFinite(n) ? "n/a" : dec(n) + "×";
const icon = (id, cls = "i") => `<svg class="${cls}" aria-hidden="true"><use href="#${id}"/></svg>`;
const state = { metric: "tokens", view: "delta", surface: "zh", tableSort: "savings" };
const LOCALES = {
  en: { code: "EN", label: "English", lang: "en" },
  es: { code: "ES", label: "Español", lang: "es" },
  fr: { code: "FR", label: "Français", lang: "fr" },
  zh: { code: "ZH", label: "中文", lang: "zh-Hans" }
};
let locale = "en";
const I18N = {
  en: {
    "nav.summary": "Summary", "nav.surfaces": "Surfaces", "nav.syntax": "Syntax", "nav.results": "Results",
    "nav.evidence": "Where it pays", "nav.loop": "How it works", "nav.method": "Method",
    "gate.label": "Language",
    "gate.title": "Choose your language",
    "gate.sub": "A benchmark for DeepSeek subagents, in four languages.",
    "gate.hint": "You can change this later from the globe button.",
    "gate.enSmall": "Continue in English", "gate.esSmall": "Continue in Spanish",
    "gate.frSmall": "Continue in French", "gate.zhSmall": "Continue in Chinese",
    "intro.h1": `Fewer tokens.<br><span class="intro-accent">Real Rust.</span>`,
    "intro.tag": "A language for DeepSeek subagents.",
    "intro.sub": "The typed layer between a DeepSeek subagent and a running binary: one checked file, no Cargo, and ordinary Rust you can read.",
    "intro.stat1": "fewer tokens", "intro.stat2": "Rust's extra output", "intro.stat3": "first-try pass",
    "intro.badge1": "DeepSeek subagents", "intro.badge2": "one file", "intro.badge3": "type-checked", "intro.badge4": "cached rustc",
    "intro.cue": "Scroll to the summary",
    "summary.h1": `<span class="line"><span>A smaller language for</span></span><span class="line"><span><em>DeepSeek subagents</em>.</span></span>`,
    "summary.lede": `Xuan keeps Rust's safety, readable output and raw speed, but collapses the agent loop: one file, no Cargo, far fewer output tokens. In the 24-task run, Chinese Xuan used <strong class="hl">{tokens}</strong> than native Rust overall, while Rust wrote <strong class="hl">{output}</strong>. On the heaviest task, Xuan wrote <strong class="hl">{peak}</strong>.`,
    "summary.tokensLess": "{pct}% fewer tokens", "summary.tokensMore": "{pct}% more tokens", "summary.outputMore": "{pct}% more output", "summary.peakLess": "{ratio} less output",
    "summary.read": "Read the benchmark", "summary.source": "Source",
    "summary.badge1": "tuned for DeepSeek subagents", "summary.badge2": "one file", "summary.badge3": "type-checked", "summary.badge4": "cached rustc",
    "summary.ledger1": "less output", "summary.ledger2": "peak less output", "summary.ledger3": "tokens / run", "summary.ledger4": "cost / success",
    "hero.eyebrow": "a language for DeepSeek subagents",
    "summary.meta": "{pass} first-try · {tasks} tasks · {seeds} · {scratch} from scratch",
    "section.overview": "One run, and its limits.", "section.surfaces": "Same program, four surfaces.",
    "section.syntax": "Why Chinese symbols?", "syntax.note": "Not decoration. Chinese keywords and types are shorter spellings for the same typed constructs, and DeepSeek already knows the concepts.",
    "section.results": "Where the tokens go.", "section.evidence": "Output-heavy tasks save. Most short ones don’t.",
    "section.how": "One file in, a binary out.", "section.method": "How to read this number.",
    "seed.one": "1 seed", "seed.other": "{n} seeds",
    "overview.note": "A DeepSeek subagent run, thinking off, temperature 0. {tasks} tasks × {seeds} × {surfaces} surfaces. {scratch} implement tasks start from scratch; {debug} debug and {modify} modify tasks start from the same broken source. Chinese is tuned; English and hybrid are untuned controls; Rust is the baseline.",
    "surfaces.note": "One lexer, one checker, one IR, one Rust backend. Only keywords and type spellings change; Chinese gets the tuned grammar card.",
    "results.note": "Tokens are prompt plus generated source. Cost is estimated from DeepSeek off-peak list prices, not a bill. Wall time includes <code>rustc</code> and OpenCode startup.",
    "evidence.note": "The gap scales with generated code: −76% total tokens on time_window, −58% on json_config, −48% on closure_stats. On short programs a fixed card premium or one retry can erase it. Xuan is cheaper on 9 of 24 tasks.",
    "how.note": "Xuan is a front end for small programs, not a replacement for Rust on large systems. It removes the setup between a prompt and a result.",
    "method.note": "One model, one 24-task suite, two seeds. “Tuned for DeepSeek” means the Chinese keywords and compact card were tuned against V4.1 Flash; it does not prove the same gap on another model. Treat it as a measured signal, not a law.",    "cta.title": "Small enough to read. Fast enough to loop.",
    "cta.star": "Star on GitHub", "cta.results": "Read the full results",
    "footer.text": "Xuan · a small language that compiles to readable Rust · built for DeepSeek subagents"
  },
  es: {
    "nav.summary": "Resumen", "nav.surfaces": "Variantes", "nav.syntax": "Sintaxis", "nav.results": "Resultados",
    "nav.evidence": "Dónde conviene", "nav.loop": "Cómo funciona", "nav.method": "Método",
    "gate.label": "Idioma",
    "gate.title": "Elige un idioma",
    "gate.sub": "La misma prueba comparativa para subagentes de DeepSeek, en cuatro idiomas.",
    "gate.hint": "Puedes cambiarlo después desde el botón del globo.",
    "gate.enSmall": "Continuar en inglés", "gate.esSmall": "Continuar en español",
    "gate.frSmall": "Continuar en francés", "gate.zhSmall": "Continuar en chino",
    "intro.h1": `Menos tokens.<br><span class="intro-accent">Rust real.</span>`,
    "intro.tag": "Un lenguaje para subagentes de DeepSeek.",
    "intro.sub": "La capa tipada entre un subagente de DeepSeek y un binario: un archivo verificado, sin Cargo y Rust legible de salida.",
    "intro.stat1": "menos tokens", "intro.stat2": "salida extra de Rust", "intro.stat3": "éxito al primer intento",
    "intro.badge1": "subagentes de DeepSeek", "intro.badge2": "un archivo", "intro.badge3": "con tipos", "intro.badge4": "rustc en caché",
    "intro.cue": "Desplázate al resumen",
    "summary.h1": `<span class="line"><span>Un lenguaje más pequeño</span></span><span class="line"><span><em>para DeepSeek</em>.</span></span>`,
    "summary.lede": `Xuan conserva la seguridad, la salida legible y la velocidad de Rust, pero reduce el bucle del agente: un archivo, sin Cargo y muchos menos tokens de salida. En la prueba de 24 tareas, Xuan en chino usó <strong class="hl">{tokens}</strong> que Rust nativo en total, mientras Rust escribió <strong class="hl">{output}</strong>. En la tarea más pesada, Xuan escribió <strong class="hl">{peak}</strong>.`,
    "summary.tokensLess": "{pct}% menos tokens", "summary.tokensMore": "{pct}% más tokens", "summary.outputMore": "{pct}% más de salida", "summary.peakLess": "{ratio} menos salida",
    "summary.read": "Ver la comparación", "summary.source": "Código",
    "summary.badge1": "ajustado para subagentes de DeepSeek", "summary.badge2": "un archivo", "summary.badge3": "con tipos", "summary.badge4": "rustc en caché",
    "summary.ledger1": "menos salida", "summary.ledger2": "pico de ahorro", "summary.ledger3": "tokens / ejec.", "summary.ledger4": "costo / éxito",
    "hero.eyebrow": "un lenguaje para subagentes de DeepSeek",
    "summary.meta": "{pass} al primer intento · {tasks} tareas · {seeds} · {scratch} desde cero",
    "section.overview": "Una ejecución y sus límites.", "section.surfaces": "El mismo programa, cuatro variantes.",
    "section.syntax": "¿Por qué símbolos chinos?", "syntax.note": "No son decoración. Las palabras clave y tipos chinos son formas más cortas de las mismas construcciones; DeepSeek ya conoce los conceptos.",
    "section.results": "Adónde van los tokens.", "section.evidence": "Las tareas con mucha salida ahorran. La mayoría de las cortas, no.",
    "section.how": "Un archivo dentro, un binario fuera.", "section.method": "Cómo leer esta cifra.",
    "seed.one": "1 semilla", "seed.other": "{n} semillas",
    "overview.note": "Una ejecución de subagente DeepSeek, sin razonamiento, temperatura 0. {tasks} tareas × {seeds} × {surfaces} variantes. {scratch} tareas de implementación parten de cero; {debug} de depuración y {modify} de modificación parten del mismo código roto. El chino está ajustado; el inglés y el híbrido son controles sin ajustar; Rust es la base.",
    "surfaces.note": "Un lexer, un verificador, una IR, un backend Rust. Solo cambian las palabras clave y la escritura de tipos; el chino recibe la tarjeta de gramática ajustada.",
    "results.note": "Los tokens son el prompt más el código generado. El costo se estima con los precios de lista de DeepSeek en horario valle, no es una factura. El tiempo total incluye <code>rustc</code> y el arranque de OpenCode.",
    "evidence.note": "La diferencia crece con el código generado: −76% de tokens totales en time_window, −58% en json_config, −48% en closure_stats. En programas cortos, un sobrecosto fijo de prompt o un reintento puede borrarla. El chino es más barato en 9 de 24 tareas.",
    "how.note": "Xuan es un front end para programas pequeños, no un reemplazo de Rust en sistemas grandes. Elimina la preparación entre un prompt y un resultado.",
    "method.note": "Un modelo, una suite de 24 tareas, dos semillas. Toma la diferencia como una señal medida, no como una ley.",    "cta.title": "Suficientemente pequeño para leerlo. Suficientemente rápido para iterar.",
    "cta.star": "Dar estrella en GitHub", "cta.results": "Ver los resultados completos",
    "footer.text": "Xuan · un lenguaje pequeño que compila a Rust legible · hecho para subagentes de DeepSeek"
  },
  fr: {
    "nav.summary": "Résumé", "nav.surfaces": "Variantes", "nav.syntax": "Syntaxe", "nav.results": "Résultats",
    "nav.evidence": "Où ça paie", "nav.loop": "Fonctionnement", "nav.method": "Méthode",
    "gate.label": "Langue",
    "gate.title": "Choisissez une langue",
    "gate.sub": "Un benchmark pour les sous-agents DeepSeek, en quatre langues.",
    "gate.hint": "Vous pourrez en changer plus tard depuis le bouton globe.",
    "gate.enSmall": "Continuer en anglais", "gate.esSmall": "Continuer en espagnol",
    "gate.frSmall": "Continuer en français", "gate.zhSmall": "Continuer en chinois",
    "intro.h1": `Moins de tokens.<br><span class="intro-accent">Du vrai Rust.</span>`,
    "intro.tag": "Un langage pour les sous-agents DeepSeek.",
    "intro.sub": "La couche typée entre un sous-agent DeepSeek et un binaire : un fichier vérifié, sans Cargo, et du Rust lisible.",
    "intro.stat1": "tokens en moins", "intro.stat2": "sortie en plus de Rust", "intro.stat3": "réussite au 1er essai",
    "intro.badge1": "sous-agents DeepSeek", "intro.badge2": "un fichier", "intro.badge3": "vérifié", "intro.badge4": "rustc en cache",
    "intro.cue": "Défiler vers le résumé",
    "summary.h1": `<span class="line"><span>Un langage plus petit</span></span><span class="line"><span><em>pour DeepSeek</em>.</span></span>`,
    "summary.lede": `Xuan conserve la sécurité, la sortie lisible et la vitesse de Rust, mais réduit la boucle de l'agent : un fichier, pas de Cargo, bien moins de tokens de sortie. Sur la série de 24 tâches, Xuan chinois a utilisé <strong class="hl">{tokens}</strong> que Rust natif au total, tandis que Rust a écrit <strong class="hl">{output}</strong>. Sur la tâche la plus lourde, Xuan a écrit <strong class="hl">{peak}</strong>.`,
    "summary.tokensLess": "{pct} % moins de tokens", "summary.tokensMore": "{pct} % de tokens en plus", "summary.outputMore": "{pct} % de sortie en plus", "summary.peakLess": "{ratio} de sortie en moins",
    "summary.read": "Voir le benchmark", "summary.source": "Source",
    "summary.badge1": "ajusté pour les sous-agents DeepSeek", "summary.badge2": "un fichier", "summary.badge3": "vérifié", "summary.badge4": "rustc en cache",
    "summary.ledger1": "moins de sortie", "summary.ledger2": "pic de sortie en moins", "summary.ledger3": "tokens / exéc.", "summary.ledger4": "coût / succès",
    "hero.eyebrow": "un langage pour les sous-agents DeepSeek",
    "summary.meta": "{pass} au premier essai · {tasks} tâches · {seeds} · {scratch} depuis zéro",
    "section.overview": "Une exécution, et ses limites.", "section.surfaces": "Même programme, quatre variantes.",
    "section.syntax": "Pourquoi des symboles chinois ?", "syntax.note": "Pas de la décoration. Les mots-clés et types chinois sont des formes plus courtes des mêmes constructions ; DeepSeek connaît déjà les concepts.",
    "section.results": "Où vont les tokens.", "section.evidence": "Les tâches à forte sortie économisent. La plupart des courtes, non.",
    "section.how": "Un fichier en entrée, un binaire en sortie.", "section.method": "Comment lire ce chiffre.",
    "seed.one": "1 seed", "seed.other": "{n} seeds",
    "overview.note": "Une exécution de sous-agent DeepSeek, réflexion désactivée, température 0. {tasks} tâches × {seeds} × {surfaces} variantes. {scratch} tâches d’implémentation partent de zéro ; {debug} de débogage et {modify} de modification partent du même source cassé. Le chinois est ajusté ; l’anglais et l’hybride sont des contrôles non ajustés ; Rust est la référence.",
    "surfaces.note": "Un lexer, un vérificateur, une IR, un backend Rust. Seuls les mots-clés et l’écriture des types changent ; le chinois reçoit la fiche de grammaire ajustée.",
    "results.note": "Les tokens comptent le prompt et le code généré. Le coût est estimé à partir des tarifs DeepSeek hors pointe, pas d’une facture. Le temps total inclut <code>rustc</code> et le démarrage d’OpenCode.",
    "evidence.note": "L’écart croît avec le code généré : −76% de tokens au total sur time_window, −58% sur json_config, −48% sur closure_stats. Sur les programmes courts, un surcoût fixe de prompt ou un nouvel essai peut l’effacer. Le chinois est moins cher sur 9 des 24 tâches.",
    "how.note": "Xuan est un front-end pour petits programmes, pas un remplacement de Rust sur les grands systèmes. Il supprime la mise en place entre un prompt et un résultat.",
    "method.note": "Un modèle, une suite de 24 tâches, deux seeds. Prenez l’écart comme un signal mesuré, pas comme une loi.",    "cta.title": "Assez petit pour être lu. Assez rapide pour boucler.",
    "cta.star": "Star sur GitHub", "cta.results": "Lire les résultats complets",
    "footer.text": "Xuan · un petit langage qui compile vers du Rust lisible · conçu pour les sous-agents DeepSeek"
  },
  zh: {
    "nav.summary": "摘要", "nav.surfaces": "形态", "nav.syntax": "语法", "nav.results": "结果",
    "nav.evidence": "收益所在", "nav.loop": "工作原理", "nav.method": "方法",
    "gate.label": "语言",
    "gate.title": "选择语言",
    "gate.sub": "面向 DeepSeek 子代理的基准测试，支持四种语言。",
    "gate.hint": "之后可以用地球按钮切换。",
    "gate.enSmall": "以英文继续", "gate.esSmall": "以西班牙语继续",
    "gate.frSmall": "以法语继续", "gate.zhSmall": "继续使用中文",
    "intro.h1": `更少 token。<br><span class="intro-accent">真正的 Rust。</span>`,
    "intro.tag": "为 DeepSeek 子代理而生。",
    "intro.sub": "DeepSeek 子代理与可执行文件之间的类型化层：一个受检文件，无 Cargo，输出可读 Rust。",
    "intro.stat1": "更少 token", "intro.stat2": "Rust 多出的输出", "intro.stat3": "首试通过",
    "intro.badge1": "DeepSeek 子代理", "intro.badge2": "一个文件", "intro.badge3": "类型检查", "intro.badge4": "rustc 缓存",
    "intro.cue": "滚动到摘要",
    "summary.h1": `<span class="line"><span>为 DeepSeek 子代理</span></span><span class="line"><span>而生的<em>更小语言</em>。</span></span>`,
    "summary.lede": `Xuan 保留 Rust 的安全性、可读输出与速度，但压缩了 agent 循环：一个文件、无 Cargo、输出 token 少得多。在 24 个任务中，中文 Xuan 总体比原生 Rust <strong class="hl">{tokens}</strong>，而 Rust 写了<strong class="hl">{output}</strong>。在最重的任务上，Xuan <strong class="hl">{peak}</strong>。`,
    "summary.tokensLess": "少用 {pct}% 的 token", "summary.tokensMore": "多用 {pct}% 的 token", "summary.outputMore": "{pct}% 的输出", "summary.peakLess": "输出少 {ratio}",
    "summary.read": "查看基准", "summary.source": "源码",
    "summary.badge1": "为 DeepSeek 子代理调优", "summary.badge2": "一个文件", "summary.badge3": "类型检查", "summary.badge4": "rustc 缓存",
    "summary.ledger1": "更少输出", "summary.ledger2": "峰值少输出", "summary.ledger3": "tokens / 次", "summary.ledger4": "成本 / 成功",
    "hero.eyebrow": "为 DeepSeek 子代理而生",
    "summary.meta": "{pass} 首试通过 · {tasks} 个任务 · {seeds} · {scratch} 个从零开始",
    "section.overview": "一次运行，以及它的边界。", "section.surfaces": "同一个程序，四种形态。",
    "section.syntax": "为什么用中文符号？", "syntax.note": "不是装饰。中文关键字和类型只是同样类型化构造的更短写法，DeepSeek 已经理解这些概念。",
    "section.results": "token 去了哪里。", "section.evidence": "输出密集的任务更省，多数短任务并不省。",
    "section.how": "一个文件进，一个二进制出。", "section.method": "如何读懂这个数字。",
    "seed.one": "1 个种子", "seed.other": "{n} 个种子",
    "overview.note": "一次 DeepSeek 子代理运行，关闭思考，temperature 0。{tasks} 个任务 × {seeds} × {surfaces} 种形态。{scratch} 个实现任务从零开始；{debug} 个调试任务和 {modify} 个修改任务共用一份有问题的源码。中文经过调优；英文和混合版是未调优的对照组；Rust 是基线。",
    "surfaces.note": "同一个词法器、同一个检查器、同一份 IR、同一个 Rust 后端。只有关键字和类型写法不同；中文使用调优过的语法卡。",
    "results.note": "token 包含 prompt 和生成的源码。成本按 DeepSeek 非高峰时段标价估算，不是账单。总耗时包含 <code>rustc</code> 和 OpenCode 启动。",
    "evidence.note": "差距随生成代码扩大：time_window 总 token 少 76%，json_config 少 58%，closure_stats 少 48%。短程序里，固定的 prompt 额外开销或一次重试就可能抹平。24 个任务中有 9 个中文更便宜。",
    "how.note": "Xuan 是面向小程序的前端，而不是大型系统里 Rust 的替代品。它去掉了从 prompt 到结果之间的搭建步骤。",
    "method.note": "一个模型、一套 24 任务测试集、两个种子。把差距当作测量信号，而不是定律。",    "cta.title": "小到可以读完，快到可以反复迭代。",
    "cta.star": "在 GitHub 上加星", "cta.results": "阅读完整结果",
    "footer.text": "Xuan · 一门编译为可读 Rust 的小语言 · 为 DeepSeek 子代理而生"
  }
};
const KPI_I18N = {
  en: { first: "First-try pass · Chinese", tokens: "Tokens / run · Chinese vs Rust", output: "Rust's extra output", cost: "Cost / success · Chinese",
    firstSub: "{first}/{runs} runs · Rust {rust}", tokensSub: "{zh} vs {rust} · lower is better", outputSub: "{rust} vs {zh} tokens/run", costSub: "Rust {rust} · {delta}% below" },
  es: { first: "Éxito al primer intento · chino", tokens: "Tokens / ejecución · chino vs Rust", output: "Salida extra de Rust", cost: "Costo / éxito · chino",
    firstSub: "{first}/{runs} ejecuciones · Rust {rust}", tokensSub: "{zh} vs {rust} · menos es mejor", outputSub: "{rust} vs {zh} tokens/ejec.", costSub: "Rust {rust} · {delta}% por debajo" },
  fr: { first: "Réussite au premier essai · chinois", tokens: "Tokens / exécution · chinois vs Rust", output: "Sortie en plus de Rust", cost: "Coût / succès · chinois",
    firstSub: "{first}/{runs} exécutions · Rust {rust}", tokensSub: "{zh} vs {rust} · moins, c’est mieux", outputSub: "{rust} vs {zh} tokens/exéc.", costSub: "Rust {rust} · {delta} % en dessous" },
  zh: { first: "首试通过 · 中文", tokens: "每次运行 token · 中文 vs Rust", output: "Rust 多出的输出", cost: "每次成功成本 · 中文",
    firstSub: "{first}/{runs} 次运行 · Rust {rust}", tokensSub: "{zh} vs {rust} · 越低越好", outputSub: "{rust} vs {zh} tokens/次", costSub: "Rust {rust} · 低 {delta}%" }
};
const BLOCK_I18N = {
  en: {
    explain: { kicker: "Why the output matters", title: "Output is the expensive part.",
      body: "The longer the program, the more of the bill is written token by token. Xuan keeps generated source short, and shorter source means fewer repair turns. On a 4,000-token task, the fixed prompt premium is noise; on a 900-token task, it is the whole result.",
      labels: ["Output / run", "Input / run", "Generation / run"], foot: "Cost is estimated from list prices, not a bill." },
    ds: { kicker: "The agent loop", title: "Built for DeepSeek subagents.",
      body: "Chinese keywords, a compact grammar card, and a check/run loop with no project setup. Everything here is measured in a DeepSeek subagent run — not assumed.",
      facts: ["no Cargo", "check + codegen", "less output without the outlier"] }
  },
  es: {
    explain: { kicker: "Por qué importa la salida", title: "La salida es la parte cara.",
      body: "Cuanto más largo el programa, más de la factura se escribe token a token. Xuan mantiene corto el código generado, y menos código significa menos turnos de reparación. En una tarea de 4.000 tokens, el sobrecosto fijo del prompt es ruido; en una de 900, es todo el resultado.",
      labels: ["Salida / ejecución", "Entrada / ejecución", "Generación / ejecución"], foot: "El costo se estima con precios de lista, no es una factura." },
    ds: { kicker: "El bucle del agente", title: "Hecho para subagentes de DeepSeek.",
      body: "Palabras clave en chino, una tarjeta de gramática compacta y un bucle check/run sin configuración de proyecto. Todo se mide en una ejecución de subagente DeepSeek, no se asume.",
      facts: ["sin Cargo", "check + codegen", "menos salida sin el valor atípico"] }
  },
  fr: {
    explain: { kicker: "Pourquoi la sortie compte", title: "La sortie est la partie chère.",
      body: "Plus le programme est long, plus la facture s’écrit token par token. Xuan garde le code généré court, et moins de code signifie moins de tours de réparation. Sur une tâche de 4 000 tokens, le surcoût fixe du prompt est du bruit ; sur une tâche de 900, c’est tout le résultat.",
      labels: ["Sortie / exécution", "Entrée / exécution", "Génération / exécution"], foot: "Le coût est estimé à partir des tarifs, pas d’une facture." },
    ds: { kicker: "La boucle de l’agent", title: "Conçu pour les sous-agents DeepSeek.",
      body: "Mots-clés chinois, fiche de grammaire compacte et boucle check/run sans configuration de projet. Tout est mesuré lors d’une exécution de sous-agent DeepSeek, rien n’est supposé.",
      facts: ["sans Cargo", "check + codegen", "moins de sortie sans l’outlier"] }
  },
  zh: {
    explain: { kicker: "为什么输出才是成本", title: "输出才是昂贵的那部分。",
      body: "程序越长，账单中按 token 计费的部分就越多。Xuan 让生成代码保持短小，代码更短意味着更少修复回合。在 4,000 token 的任务里，固定的 prompt 额外开销只是噪声；在 900 token 的任务里，它就是全部结果。",
      labels: ["输出 / 次", "输入 / 次", "生成 / 次"], foot: "成本按标价估算，不是账单。" },
    ds: { kicker: "Agent 循环", title: "为 DeepSeek 子代理而生。",
      body: "中文关键字、精简语法卡，以及无需项目配置的检查/运行循环。所有数据都来自 DeepSeek 子代理实测，而非假设。",
      facts: ["无 Cargo", "检查 + 代码生成", "剔除异常值后输出仍更少"] }
  }
};const FEATURE_I18N = {
  en: {
    kicker: "{tasks} tasks · output + total tokens",
    title: "Rust writes <span class=\"hl\">~{pct}% more output</span>. The heavier the task, the wider the gap.",
    note: "Xuan wrote <b>{zhOut}</b> output tokens per run; Rust wrote <b>{rustOut}</b>. On <b>json_config</b>, both passed first try and Rust wrote <b>{jsX}×</b> more; on <b>time_window</b>, <b>{twX}×</b> more across two attempts. Input was nearly equal ({zhIn} vs {rustIn}).",
    foot: "Chinese and Rust each passed <b>{runs}/{runs}</b>. Xuan needed <b>{zhExtra}</b> extra attempts, Rust <b>{rustExtra}</b>. Generation was <b>{gen}%</b> faster."
  },
  es: {
    kicker: "{tasks} tareas · salida + tokens totales",
    title: "Rust escribe <span class=\"hl\">~{pct}% más de salida</span>. Cuanto más pesada la tarea, mayor la diferencia.",
    note: "Xuan escribió <b>{zhOut}</b> tokens de salida por ejecución; Rust, <b>{rustOut}</b>. En <b>json_config</b>, ambos pasaron al primer intento y Rust escribió <b>{jsX}×</b> más; en <b>time_window</b>, <b>{twX}×</b> más en dos intentos. La entrada fue casi igual ({zhIn} vs {rustIn}).",
    foot: "Xuan en chino y Rust superaron <b>{runs}/{runs}</b>. Xuan necesitó <b>{zhExtra}</b> intentos extra; Rust, <b>{rustExtra}</b>. La generación fue <b>{gen}%</b> más rápida."
  },
  fr: {
    kicker: "{tasks} tâches · sortie + tokens totaux",
    title: "Rust écrit <span class=\"hl\">~{pct}% de sortie en plus</span>. Plus la tâche est lourde, plus l'écart se creuse.",
    note: "Xuan a écrit <b>{zhOut}</b> tokens de sortie par exécution ; Rust, <b>{rustOut}</b>. Sur <b>json_config</b>, les deux ont réussi du premier coup et Rust a écrit <b>{jsX}×</b> de plus ; sur <b>time_window</b>, <b>{twX}×</b> de plus en deux essais. L'entrée était presque égale ({zhIn} vs {rustIn}).",
    foot: "Xuan chinois et Rust ont chacun réussi <b>{runs}/{runs}</b>. Xuan a eu besoin de <b>{zhExtra}</b> essais supplémentaires, Rust de <b>{rustExtra}</b>. La génération a été <b>{gen}%</b> plus rapide."
  },
  zh: {
    kicker: "{tasks} 个任务 · 输出 + 总 token",
    title: "Rust 多写约 <span class=\"hl\">{pct}% 的输出</span>。任务越重，差距越大。",
    note: "Xuan 每次运行写 <b>{zhOut}</b> 个输出 token，Rust 写 <b>{rustOut}</b> 个。在 <b>json_config</b> 上，两者都首试通过，Rust 多写 <b>{jsX}×</b>；在 <b>time_window</b> 上，Rust 两次尝试合计多写 <b>{twX}×</b>。输入几乎相同（{zhIn} vs {rustIn}）。",
    foot: "中文 Xuan 与 Rust 各有 <b>{runs}/{runs}</b> 次最终通过。Xuan 多用了 <b>{zhExtra}</b> 次尝试，Rust 为 <b>{rustExtra}</b>。生成快 <b>{gen}%</b>。"
  }
};
function fill(s, vars = {}) {
  return String(s).replace(/\{(\w+)\}/g, (_, k) => vars[k] == null ? "" : String(vars[k]));
}
function t(key, vars = {}) {
  const pack = I18N[locale] || I18N.en;
  return fill(pack[key] || I18N.en[key] || key, vars);
}
function dec(n) { return (locale === "es" || locale === "fr") ? Number(n).toFixed(1).replace(".", ",") : Number(n).toFixed(1); }

const TASK_CODE = {
  zh: "函 main() {\n    印(iso_time(0, 0))\n    印(iso_time(0, 60))\n    印(iso_time(1700000000, -300))\n    印(iso_date(1700000000, 330))\n    印(clock_time(1700000000, 60))\n    印(unix_time(2023, 11, 14, 23, 13, 20, 60))\n}",
  rust: "fn iso_time(ts: i64, offset_min: i64) -> String {\n    let local = ts + offset_min * 60;\n    let days = local.div_euclid(86400);\n    let secs = local.rem_euclid(86400);\n\n    let (y, m, d) = civil_from_days(days);\n    let hh = secs / 3600;\n    let mm = (secs % 3600) / 60;\n    let ss = secs % 60;\n\n    let zone = if offset_min == 0 {\n        \"Z\".to_string()\n    } else {\n        let sign = if offset_min < 0 { '-' } else { '+' };\n        let abs = offset_min.abs();\n        format!(\"{}{:02}:{:02}\", sign, abs / 60, abs % 60)\n    };\n\n    format!(\"{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}\", y, m, d, hh, mm, ss, zone)\n}\n\nfn iso_date(ts: i64, offset_min: i64) -> String {\n    let local = ts + offset_min * 60;\n    let days = local.div_euclid(86400);\n    let (y, m, d) = civil_from_days(days);\n    format!(\"{:04}-{:02}-{:02}\", y, m, d)\n}\n\nfn clock_time(ts: i64, offset_min: i64) -> String {\n    let local = ts + offset_min * 60;\n    let secs = local.rem_euclid(86400);\n    let hh = secs / 3600;\n    let mm = (secs % 3600) / 60;\n    let ss = secs % 60;\n    format!(\"{:02}:{:02}:{:02}\", hh, mm, ss)\n}\n\nfn unix_time(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64, offset_min: i64) -> i64 {\n    let days = days_from_civil(year, month, day);\n    days * 86400 + hour * 3600 + minute * 60 + second - offset_min * 60\n}\n\nfn civil_from_days(z: i64) -> (i64, i64, i64) {\n    let z = z + 719468;\n    let era = if z >= 0 { z } else { z - 146096 } / 146097;\n    let doe = z - era * 146097;\n    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;\n    let y = yoe + era * 400;\n    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);\n    let mp = (5 * doy + 2) / 153;\n    let d = doy - (153 * mp + 2) / 5 + 1;\n    let m = if mp < 10 { mp + 3 } else { mp - 9 };\n    let y = if m <= 2 { y + 1 } else { y };\n    (y, m, d)\n}\n\nfn days_from_civil(y: i64, m: i64, d: i64) -> i64 {\n    let y = if m <= 2 { y - 1 } else { y };\n    let era = if y >= 0 { y } else { y - 399 } / 400;\n    let yoe = y - era * 400;\n    let mp = if m > 2 { m - 3 } else { m + 9 };\n    let doy = (153 * mp + 2) / 5 + d - 1;\n    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;\n    era * 146097 + doe - 719468\n}\n\nfn main() {\n    println!(\"{}\", iso_time(0, 0));\n    println!(\"{}\", iso_time(0, 60));\n    println!(\"{}\", iso_time(1700000000, -300));\n    println!(\"{}\", iso_date(1700000000, 330));\n    println!(\"{}\", clock_time(1700000000, 60));\n    println!(\"{}\", unix_time(2023, 11, 14, 23, 13, 20, 60));\n}"
};
const EXAMPLES = {
  zh: {
    file: "pair.zh.xn",
    cmd: "xuan run pair.zh.xn",
    role: "中文 · compact",
    code: `构 Pair { total: 整, count: 整 }\n\n函 求和(xs: [整]) -> 整 {\n  设 t=0\n  逐 x 于 xs { t=t+x }\n  t\n}\n\n函 main() {\n  设 xs=[1,2,3]\n  推(xs,4)\n  设 p=Pair { total: 求和(xs), count: 长(xs) }\n  印 p.total\n  印 p.count\n}`,
    output: "10\n4",
    diff: [["fn", "函"], ["let mut", "设"], ["for x in", "逐 x 于"], ["struct", "构"], ["print", "印"]]
  },
  en: {
    file: "pair.xn",
    cmd: "xuan run pair.xn",
    role: "English · conventional",
    code: `struct Pair { total: int, count: int }\n\nfn sum(xs: [int]) -> int {\n  let mut t = 0\n  for x in xs { t = t + x }\n  t\n}\n\nfn main() {\n  let mut xs = [1, 2, 3]\n  push(xs, 4)\n  let p = Pair { total: sum(xs), count: len(xs) }\n  print(p.total)\n  print(p.count)\n}`,
    output: "10\n4",
    diff: [["println!", "print"], ["vec![]", "[]"], ["xs.push()", "push(xs)"], [";", "none"], ["iter().sum()", "sum()"]]
  },
  hy: {
    file: "pair.hy.xn",
    cmd: "xuan run pair.hy.xn",
    role: "Hybrid · mixed",
    code: `struct Pair { total: 整, count: 整 }\n\nfn sum(xs: [整]) -> 整 {\n  let mut t = 0\n  for x 于 xs { t = t + x }\n  t\n}\n\nfn main() {\n  let mut xs = [1, 2, 3]\n  push(xs, 4)\n  let p = Pair { total: sum(xs), count: len(xs) }\n  print(p.total)\n  print(p.count)\n}`,
    output: "10\n4",
    diff: [["int", "整"], ["string", "串"], ["for x in", "for x 于"], ["types", "中文类型"]]
  },
  rust: {
    file: "pair.rs",
    cmd: "rustc pair.rs && ./pair",
    role: "Rust · baseline",
    code: `struct Pair { total: i64, count: i64 }\n\nfn main() {\n  let mut xs: Vec<i64> = vec![1, 2, 3];\n  xs.push(4);\n  let p = Pair { total: xs.iter().sum(), count: xs.len() as i64 };\n  println!("{}", p.total);\n  println!("{}", p.count);\n}`,
    output: "10\n4",
    diff: []
  }
};

function rowsFor(variant) { return DATA.filter(r => r.variant === variant); }
function stats(rows) {
  const n = rows.length;
  const successes = rows.filter(r => r.success).length;
  const first = rows.filter(r => r.success && r.attempts === 1).length;
  const input = rows.reduce((a, r) => a + (r.input_tokens || 0), 0);
  const output = rows.reduce((a, r) => a + (r.output_tokens || 0), 0);
  const cost = rows.reduce((a, r) => a + (r.cost_usd || 0), 0);
  const wall = rows.reduce((a, r) => a + (r.elapsed_ms || 0), 0);
  const gen = rows.reduce((a, r) => a + (r.generation_ms || 0), 0);
  return {
    runs: n, successes, first,
    tokens: input + output,
    tokensPerRun: n ? (input + output) / n : null,
    inputPerRun: n ? input / n : null,
    outputPerRun: n ? output / n : null,
    costPerSuccess: successes ? cost / successes : null,
    wallPerRun: n ? wall / n : null,
    genPerRun: n ? gen / n : null,
    pass: n ? successes / n : null,
    pass1: n ? first / n : null
  };
}
function variantStats(v) { return stats(rowsFor(v)); }
function baseline() { return variantStats("rust"); }
function pctChange(a, b) { return a == null || b == null || b === 0 ? null : (a - b) / b * 100; }
function outputRatio(zh, rust) { return !zh.outputPerRun || !rust.outputPerRun ? null : rust.outputPerRun / zh.outputPerRun; }
function cheaperCount() {
  return ALL_TASKS.filter(t => {
    const z = stats(DATA.filter(r => r.task === t && r.variant === "zh")).tokensPerRun;
    const r = stats(DATA.filter(r => r.task === t && r.variant === "rust")).tokensPerRun;
    return z != null && r != null && z < r;
  }).length;
}
function taskAgg() {
  return ALL_TASKS.map(task => {
    const zh = stats(DATA.filter(r => r.task === task && r.variant === "zh"));
    const rust = stats(DATA.filter(r => r.task === task && r.variant === "rust"));
    const d = pctChange(zh.tokensPerRun, rust.tokensPerRun);
    const kindRow = DATA.find(r => r.task === task);
    return {
      task,
      kind: kindRow ? kindRow.kind : "task",
      zh,
      rust,
      d,
      dTok: zh.tokensPerRun == null || rust.tokensPerRun == null ? null : zh.tokensPerRun - rust.tokensPerRun,
      outRatio: outputRatio(zh, rust),
      zhRetry: DATA.some(r => r.task === task && r.variant === "zh" && r.attempts > 1),
      rustRetry: DATA.some(r => r.task === task && r.variant === "rust" && r.attempts > 1)
    };
  }).filter(x => x.d != null);
}
function kindCounts() {
  const counts = {};
  ALL_TASKS.forEach(task => {
    const row = DATA.find(r => r.task === task);
    const kind = row ? row.kind : "task";
    counts[kind] = (counts[kind] || 0) + 1;
  });
  return counts;
}
function seedCount() {
  return ALL_TASKS.length && VARIANTS.length ? DATA.length / (ALL_TASKS.length * VARIANTS.length) : 1;
}
function seedLabel() {
  const seeds = seedCount();
  return seeds === 1 ? t("seed.one") : t("seed.other", { n: seeds.toFixed(seeds % 1 ? 1 : 0) });
}
function friendlyModel() {
  const raw = META.model || "unknown model";
  return /deepseek-v4\.1/i.test(raw) ? "DeepSeek V4.1 Flash" : raw.replace(/^.*\//, "").replace(/#.*$/, "");
}

function applyI18n() {
  const pack = I18N[locale] || I18N.en;
  const L = LOCALES[locale] || LOCALES.en;
  document.documentElement.lang = L.lang;
  $("#lang-btn")?.setAttribute("aria-label", `${pack["gate.label"]}: ${L.label}`);
  setText("#lang-title", pack["gate.title"]);
  setText(".lang-sub", pack["gate.sub"]);
  setText(".lang-hint", pack["gate.hint"]);
  ["en", "es", "fr", "zh"].forEach(code => setText(`[data-lang="${code}"] small`, pack["gate." + code + "Small"]));
  const navKey = { hero: "summary", surfaces: "surfaces", benchmark: "results", evidence: "evidence", loop: "loop", method: "method" };
  $$("[data-section]").forEach(a => {
    const key = "nav." + (navKey[a.dataset.section] || a.dataset.section);
    if (pack[key]) a.textContent = pack[key];
  });
  setHTML(".intro h1", pack["intro.h1"]);
  setText(".intro-tag", pack["intro.tag"]);
  setText(".intro-cue span", pack["intro.cue"]);
  setHTML("#hero h1", pack["summary.h1"]);
  setText("#hero-eyebrow-dim", "/ " + pack["hero.eyebrow"]);
  $$(".ledger div span").forEach((el, i) => setTextEl(el, pack["summary.ledger" + (i + 1)]));
  const heroIcons = ["i-deepseek", "i-cube", "i-check", "i-terminal"];
  $$(".hero-badges .badge").forEach((el, i) => {
    setHTML(`.hero-badges .badge:nth-child(${i + 1})`, icon(heroIcons[i], "i") + `<span>${esc(pack["summary.badge" + (i + 1)] || "")}</span>`);
  });
  const primary = $("#hero .hero-actions .btn-primary");
  if (primary) primary.innerHTML = `${esc(pack["summary.read"])} ${icon("i-arrow-down")}`;
  const source = $("#hero .hero-actions .btn:not(.btn-primary)");
  if (source) source.innerHTML = `${icon("i-github")} ${esc(pack["summary.source"])}`;
  const sections = { overview: "section.overview", surfaces: "section.surfaces", syntax: "section.syntax", benchmark: "section.results", evidence: "section.evidence", loop: "section.how", method: "section.method" };
  Object.entries(sections).forEach(([id, key]) => setText(`#${id} .section-head h2`, pack[key]));
  setHTML("#surfaces .section-head .section-note", pack["surfaces.note"]);
  setHTML("#syntax .section-head .section-note", pack["syntax.note"]);
  setHTML("#benchmark .section-head .section-note", pack["results.note"]);
  setHTML("#evidence .section-head .section-note", pack["evidence.note"]);
  setHTML("#loop .section-head .section-note", pack["how.note"]);
  setHTML("#method .section-head .section-note", pack["method.note"]);
  const B = BLOCK_I18N[locale] || BLOCK_I18N.en;
  setText("#overview .explain .panel-kicker", B.explain.kicker);
  setText("#overview .explain h3", B.explain.title);
  setText("#overview .explain > p:nth-of-type(2)", B.explain.body);
  setText("#overview .explain > p:nth-of-type(3)", B.explain.foot);
  $$("#overview .explain .stat-list dt").forEach((el, i) => setTextEl(el, B.explain.labels[i]));
  setText("#overview .deepseek-strip .panel-kicker", B.ds.kicker);
  setText("#overview .deepseek-strip h3", B.ds.title);
  setText("#overview .deepseek-strip .ds-copy p:nth-of-type(2)", B.ds.body);
  $$("#overview .deepseek-strip .ds-facts span").forEach((el, i) => setTextEl(el, B.ds.facts[i]));
  setText(".cta-band h2", pack["cta.title"]);
  const ctaButtons = $$(".cta-band .cta-actions .btn");
  if (ctaButtons[0]) ctaButtons[0].innerHTML = `${icon("i-github")} ${esc(pack["cta.star"])}`;
  if (ctaButtons[1]) ctaButtons[1].innerHTML = `${esc(pack["cta.results"])} ${icon("i-arrow-right")}`;
  const foot = $(".foot-left");
  if (foot) foot.innerHTML = `<span class="mark-mini">玄</span>${esc(pack["footer.text"])}`;
}
function setTextEl(el, value) { if (el && value != null) el.textContent = value; }

let gateOpen = false;
let introStarted = false;
function openGate() {
  const gate = $("#lang-gate");
  if (!gate) return;
  gateOpen = true;
  gate.classList.remove("closing");
  gate.classList.add("on");
  document.documentElement.classList.add("gate-open");
  setTimeout(() => {
    const target = gate.querySelector('.lang-option[aria-current="true"]') || gate.querySelector(".lang-option");
    target?.focus();
  }, 60);
}
function closeGate(startIntro) {
  const gate = $("#lang-gate");
  if (gate) {
    gate.classList.add("closing");
    setTimeout(() => gate.classList.remove("on", "closing"), 280);
  }
  document.documentElement.classList.remove("gate-open");
  gateOpen = false;
  if (startIntro) {
    document.documentElement.classList.add("intro-ready");
    if (!introStarted) { introStarted = true; sfx("reveal"); }
    if (soundOn && ambWant) startPad();
  }
}
function setLanguage(code) {
  locale = LOCALES[code] ? code : "en";
  try { localStorage.setItem("xuan:lang", locale); } catch {}
  applyI18n();
  renderHero();
  renderKpis();
  renderHeadline();
  renderMethod();
  $$(".lang-option").forEach(b => b.setAttribute("aria-current", String(b.dataset.lang === locale)));
  sfx("lang");
}
function initGate() {
  let saved = "en", hasSaved = false;
  try { saved = localStorage.getItem("xuan:lang") || "en"; hasSaved = !!localStorage.getItem("xuan:lang"); } catch {}
  locale = LOCALES[saved] ? saved : "en";
  applyI18n();
  $$(".lang-option").forEach(b => {
    b.setAttribute("aria-current", String(b.dataset.lang === locale));
    b.addEventListener("click", () => {
      setLanguage(b.dataset.lang);
      closeGate(true);
    });
  });
  $("#lang-close")?.addEventListener("click", () => { closeGate(true); if (soundOn && ambWant) startPad(); });
  $("#lang-btn")?.addEventListener("click", () => { sfx("nav"); openGate(); });
  document.addEventListener("keydown", e => {
    if (!gateOpen) return;
    if (e.key === "Escape") { closeGate(true); return; }
    if (e.key !== "Tab") return;
    const f = $$("#lang-gate button:not([disabled])").filter(el => el.offsetParent !== null);
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  });
  if (hasSaved) {
    closeGate(true);
  } else {
    openGate();
  }
}

function formatValue(v, fmt) {
  if (v == null || !isFinite(v)) return "n/a";
  if (fmt === "pct1") return dec(Math.round(v * 1000) / 10) + "%";
  if (fmt === "signed1") return (v > 0 ? "+" : v < 0 ? "−" : "") + dec(Math.abs(v)) + "%";
  if (fmt === "ratio") return dec(Math.abs(v)) + "×";
  if (fmt === "pctMore") return Math.round(v) + "%";
  if (fmt === "money") return "$" + Number(v).toFixed(6);
  return Math.round(v).toLocaleString();
}
function setText(sel, text) { const el = $(sel); if (el) el.textContent = text; }
function setHTML(sel, html) { const el = $(sel); if (el) el.innerHTML = html; }

function renderHero() {
  const zh = variantStats("zh");
  const rust = baseline();
  const d = pctChange(zh.tokensPerRun, rust.tokensPerRun);
  const out = outputRatio(zh, rust);
  const costD = pctChange(zh.costPerSuccess, rust.costPerSuccess);
  if (d == null) return;
  const counts = kindCounts();
  const agg = taskAgg();
  const peak = agg.reduce((a, b) => (b.outRatio || 0) > (a.outRatio || 0) ? b : a, { outRatio: 0, task: "" });
  const peakRatio = peak.outRatio ? `${Math.round(peak.outRatio)}×` : "n/a";
  const outPct = out == null ? 0 : Math.max(0, Math.round((out - 1) * 100 / 10) * 10);
  const tokensPhrase = d <= 0
    ? t("summary.tokensLess", { pct: dec(Math.abs(d)) })
    : t("summary.tokensMore", { pct: dec(Math.abs(d)) });
  const outputPhrase = t("summary.outputMore", { pct: outPct });
  const peakPhrase = t("summary.peakLess", { ratio: peakRatio });
  setText("#hero-tokens", signed1(d));
  setText("#hero-output", out == null ? "n/a" : ratioText(out));
  setText("#hero-peak", peakRatio);
  const peakEl = $("#hero-peak");
  if (peakEl) {
    peakEl.title = peak.task || "";
    peakEl.setAttribute("aria-label", `${peakRatio} less output${peak.task ? " on " + peak.task : ""}`);
  }
  setText("#hero-cost", signed1(costD));
  setHTML("#hero-lede", t("summary.lede", { tokens: tokensPhrase, output: outputPhrase, peak: peakPhrase }));
  setText("#hero-meta", t("summary.meta", { pass: pct1(zh.pass1), tasks: ALL_TASKS.length, seeds: seedLabel(), scratch: counts.implement || 0 }));
}

function renderKpis() {
  const zh = variantStats("zh");
  const rust = baseline();
  const d = pctChange(zh.tokensPerRun, rust.tokensPerRun);
  const out = outputRatio(zh, rust);
  const costD = pctChange(zh.costPerSuccess, rust.costPerSuccess);
  const K = KPI_I18N[locale] || KPI_I18N.en;
  const cards = [
    {
      k: K.first,
      v: zh.pass1,
      f: "pct1",
      s: fill(K.firstSub, { first: zh.first, runs: zh.runs, rust: pct1(rust.pass1) }),
      c: "var(--pine)",
      cls: zh.pass1 != null && rust.pass1 != null && zh.pass1 >= rust.pass1 ? "good" : "bad"
    },
    {
      k: K.tokens,
      v: d,
      f: "signed1",
      s: fill(K.tokensSub, { zh: int(zh.tokensPerRun), rust: int(rust.tokensPerRun) }),
      c: "var(--cinnabar)",
      cls: d != null && d <= 0 ? "good" : "bad"
    },
    {
      k: K.output,
      v: out == null ? null : Math.round((out - 1) * 100 / 10) * 10,
      f: "pctMore",
      s: fill(K.outputSub, { rust: int(rust.outputPerRun), zh: int(zh.outputPerRun) }),
      c: "var(--accent)",
      cls: out != null && out >= 1 ? "good" : "bad"
    },
    {
      k: K.cost,
      v: zh.costPerSuccess,
      f: "money",
      s: fill(K.costSub, { rust: money(rust.costPerSuccess), delta: costD == null ? "n/a" : dec(Math.abs(costD)) }),
      c: "var(--ochre)",
      cls: costD != null && costD <= 0 ? "good" : "bad"
    }
  ];
  setHTML("#kpis", cards.map(c => `
    <article class="kpi" style="--c:${c.c}">
      <div class="kpi-k">${esc(c.k)}</div>
      <b class="kpi-value ${c.cls}">${esc(formatValue(c.v, c.f))}</b>
      <div class="kpi-s">${c.s}</div>
    </article>`).join(""));
}

function renderHeadline() {
  const zh = variantStats("zh");
  const rust = baseline();
  const d = pctChange(zh.tokensPerRun, rust.tokensPerRun);
  const out = outputRatio(zh, rust);
  const genD = pctChange(zh.genPerRun, rust.genPerRun);
  const inputD = pctChange(zh.inputPerRun, rust.inputPerRun);
  setText("#headline-kicker", `${ALL_TASKS.length} tasks · output + total tokens`);
  if (d == null) {
    setText("#headline-copy", "No Chinese baseline in this record.");
    setText("#headline-note", "");
    setText("#headline-foot", "");
    setHTML("#core-bars", `<div class="empty">No comparison data.</div>`);
    return;
  }
  const agg = taskAgg();
  const tw = agg.find(x => x.task === "time_window");
  const js = agg.find(x => x.task === "json_config");
  const outPct = out == null ? 0 : Math.max(0, Math.round((out - 1) * 100 / 10) * 10);
  const extra = v => DATA.filter(r => r.variant === v).reduce((a, r) => a + Math.max(0, (r.attempts || 1) - 1), 0);
  const F = FEATURE_I18N[locale] || FEATURE_I18N.en;
  setText("#headline-kicker", fill(F.kicker, { tasks: ALL_TASKS.length }));
  setHTML("#headline-copy", fill(F.title, { pct: outPct }));
  setHTML("#headline-note", fill(F.note, {
    zhOut: int(zh.outputPerRun), rustOut: int(rust.outputPerRun),
    jsX: js ? Math.round(js.outRatio) : 0, twX: tw ? Math.round(tw.outRatio) : 0,
    zhIn: int(zh.inputPerRun), rustIn: int(rust.inputPerRun)
  }));
  setHTML("#headline-foot", fill(F.foot, {
    runs: zh.runs, zhExtra: extra("zh"), rustExtra: extra("rust"), gen: Math.abs(genD).toFixed(1)
  }));
  const max = Math.max(zh.tokensPerRun || 0, rust.tokensPerRun || 0, 1);
  setHTML("#core-bars", [
    { id: "zh", s: zh },
    { id: "rust", s: rust }
  ].map(x => `
    <div class="duo-row">
      <div class="duo-label" style="--c:${vmeta(x.id).c}"><i></i>${esc(vmeta(x.id).label)}</div>
      <div class="duo-track"><div class="duo-fill" style="width:${x.s.tokensPerRun / max * 100}%;--c:${vmeta(x.id).c}"></div></div>
      <div class="duo-value"><b>${int(x.s.tokensPerRun)}</b> tok/run</div>
    </div>`).join(""));
  setText("#overview-output-zh", int(zh.outputPerRun));
  setText("#overview-output-rust", int(rust.outputPerRun));
  setText("#overview-input-zh", int(zh.inputPerRun));
  setText("#overview-input-rust", int(rust.inputPerRun));
  setText("#overview-gen-zh", ms(zh.genPerRun));
  setText("#overview-gen-rust", ms(rust.genPerRun));
  replayFills($("#core-bars"));
}

function renderSurfaceTabs() {
  const order = ["zh", "en", "hy", "rust"];
  setHTML("#surface-tabs", order.map((id, i) => {
    const m = vmeta(id);
    return `<button class="surface-tab" type="button" role="tab" id="tab-${id}" aria-controls="example-code-panel" data-surface="${id}" aria-selected="${state.surface === id}" tabindex="${state.surface === id ? 0 : -1}" style="--c:${m.c}">
      <span class="num">0${i + 1}</span>
      <strong${id === "zh" ? ' lang="zh-Hans"' : ""}>${esc(m.label)}</strong>
      <span class="role">${esc(m.role)}</span>
      <small>${esc(COPY[id] || m.note)}</small>
    </button>`;
  }).join(""));
}
function selectSurface(id) {
  if (!EXAMPLES[id]) return;
  state.surface = id;
  $$("[data-surface]").forEach(btn => {
    const on = btn.dataset.surface === id;
    btn.setAttribute("aria-selected", String(on));
    btn.tabIndex = on ? 0 : -1;
  });
  renderExample();
  sfx("tab");
}

function highlight(code) {
  const kw = new Set(["fn", "struct", "let", "mut", "if", "else", "while", "for", "in", "return", "break", "continue", "true", "false", "print", "函", "构", "令", "变", "若", "否则", "当", "逐", "于", "返", "停", "续", "真", "假", "印", "设"]);
  const ty = new Set(["int", "bool", "string", "整", "布", "串"]);
  return code.split("\n").map(line => {
    const m = line.match(/^(\s*)(\/\/|#)(.*)$/);
    if (m) return m[1] + `<span class="com">${escCode(m[2] + m[3])}</span>`;
    let out = escCode(line);
    out = out.replace(/(".*?")|([A-Za-z_][A-Za-z0-9_]*|\p{Script=Han}+)|(\d+)/gu, (all, str, word, num) => {
      if (str) return `<span class="str">${str}</span>`;
      if (num) return `<span class="num">${num}</span>`;
      if (kw.has(word)) return `<span class="kw">${word}</span>`;
      if (ty.has(word)) return `<span class="ty">${word}</span>`;
      if (/^[A-Z]/.test(word)) return `<span class="ty">${word}</span>`;
      return word;
    });
    return out;
  }).join("\n");
}

function renderExample() {
  const x = EXAMPLES[state.surface];
  const m = vmeta(state.surface);
  setHTML("#code-file", `<i style="--c:${m.c}"></i><span>${esc(x.file)}</span>`);
  setText("#code-role", x.role);
  setHTML("#example-code", highlight(x.code));
  const codeEl = $("#example-code");
  if (codeEl) codeEl.setAttribute("lang", state.surface === "rust" ? "rust" : state.surface === "en" ? "en" : "zh-Hans");
  const panel = $("#example-code-panel");
  if (panel) panel.setAttribute("aria-labelledby", "tab-" + state.surface);
  setHTML("#surface-title", `<span${state.surface === "zh" ? ' lang="zh-Hans"' : ""}>${esc(m.label)}</span> <span class="role">${esc(m.role)}</span>`);
  setText("#surface-copy", COPY[state.surface] || m.note);
  setText("#diff-label", state.surface === "rust" ? "Baseline" : `Rust → ${m.label}`);
  setHTML("#diff-strip", x.diff.length
    ? x.diff.map(([a, b]) => `<span class="diff-chip"><i>${esc(a)}</i><b>${esc(b)}</b></span>`).join("")
    : `<span class="diff-chip"><i>baseline</i><b>plain Rust</b></span>`);
  const out = $("#sample-output");
  out.classList.remove("on");
  out.innerHTML = "";
  setText("#run-note", "pre-recorded output, not a benchmark run");
}

function renderSurfaceBars() {
  const base = baseline();
  const value = s => state.metric === "tokens" ? s.tokensPerRun : state.metric === "cost" ? s.costPerSuccess : s.wallPerRun;
  const label = state.metric === "tokens" ? "tokens per run" : state.metric === "cost" ? "cost per success" : "wall time per run";
  const baseVal = value(base);
  const rows = VARIANTS.map(v => ({ v, s: variantStats(v) })).filter(x => value(x.s) != null);
  setText("#surface-kicker", `${label} · ${ALL_TASKS.length} tasks`);
  setText("#surface-sub", state.view === "delta"
    ? `Change versus Rust. Left is ${state.metric === "time" ? "faster" : state.metric === "cost" ? "cheaper" : "fewer"}.`
    : `Absolute ${label}. Lower is better.`);
  setText("#view-toggle", state.view === "delta" ? "Show absolute" : "Show delta");
  $("#view-toggle").setAttribute("aria-pressed", String(state.view === "absolute"));
  if (!rows.length) {
    setHTML("#surface-bars", `<div class="empty">No runs match this record.</div>`);
    setHTML("#surface-axis", "");
    return;
  }
  if (state.view === "delta" && baseVal) {
    const scale = Math.max(5, Math.ceil(Math.max(1, ...rows.map(x => Math.abs(pctChange(value(x.s), baseVal) || 0))) / 5) * 5);
    setHTML("#surface-axis", `<span>−${scale}%</span><span>Rust</span><span>+${scale}%</span>`);
    setHTML("#surface-bars", rows.map(x => {
      const v = value(x.s);
      const d = pctChange(v, baseVal);
      const w = Math.min(50, Math.abs(d || 0) / scale * 50);
      const cls = x.v === "rust" || d == null ? "" : d <= 0 ? "good" : "bad";
      const abs = state.metric === "tokens" ? int(v) : state.metric === "cost" ? money(v) : ms(v);
      return `<div class="bar-row">
        <div class="bar-label" style="--c:${vmeta(x.v).c}"><i></i><b>${esc(vmeta(x.v).label)}</b><small>${esc(vmeta(x.v).note)}</small></div>
        <div class="bar-track"><span class="mid"></span>${x.v !== "rust" && d != null ? `<span class="bar-fill ${d < 0 ? "neg" : "pos"}" style="width:${w}%;--c:${vmeta(x.v).c}"></span>` : ""}</div>
        <div class="bar-value ${cls}"><b>${x.v === "rust" ? "baseline" : d == null ? "n/a" : signed1(d)}</b><small>${abs}</small></div>
      </div>`;
    }).join(""));
  } else {
    const max = Math.max(...rows.map(x => value(x.s)), state.metric === "cost" ? 0.000001 : 1);
    const axisMax = state.metric === "tokens" ? int(max) : state.metric === "cost" ? money(max) : ms(max);
    setHTML("#surface-axis", `<span>0</span><span>${label}</span><span>${axisMax}</span>`);
    setHTML("#surface-bars", rows.map(x => {
      const v = value(x.s);
      const abs = state.metric === "tokens" ? int(v) : state.metric === "cost" ? money(v) : ms(v);
      const unit = state.metric === "tokens" ? "tokens/run" : state.metric === "cost" ? "per success" : "wall/run";
      return `<div class="bar-row">
        <div class="bar-label" style="--c:${vmeta(x.v).c}"><i></i><b>${esc(vmeta(x.v).label)}</b><small>${esc(vmeta(x.v).note)}</small></div>
        <div class="bar-track"><span class="bar-fill abs" style="width:${v / max * 100}%;--c:${vmeta(x.v).c}"></span></div>
        <div class="bar-value"><b>${abs}</b><small>${unit}</small></div>
      </div>`;
    }).join(""));
  }
  const barsEl = $("#surface-bars");
  if (barsEl) {
    barsEl.setAttribute("role", "img");
    barsEl.setAttribute("aria-label", `${label} by surface versus Rust: ` + rows.map(x => {
      const v = value(x.s);
      const abs = state.metric === "tokens" ? int(v) : state.metric === "cost" ? money(v) : ms(v);
      return `${vmeta(x.v).label} ${abs}`;
    }).join(", "));
  }
  const cheaper = cheaperCount();
  setHTML("#coverage-note", state.metric === "tokens"
    ? `Chinese is cheaper on <b>${cheaper}</b> of ${ALL_TASKS.length} tasks. A few output-heavy tasks drive the aggregate.`
    : state.metric === "cost"
      ? `Estimated cost per successful run. Chinese ${money(variantStats("zh").costPerSuccess)} vs Rust ${money(base.costPerSuccess)}.`
      : `Wall time includes <code>rustc</code> and OpenCode startup. Lower is better.`);
  replayFills($("#surface-bars"));
}

function renderAnatomy() {
  const rows = VARIANTS.map(v => ({ v, s: variantStats(v) })).filter(x => x.s.inputPerRun != null);
  const max = Math.max(...rows.map(x => x.s.inputPerRun + x.s.outputPerRun), 1);
  const zh = variantStats("zh");
  const rust = baseline();
  const out = outputRatio(zh, rust);
  setText("#output-ratio", out == null ? "n/a" : ratioText(out));
  setText("#output-compare", `${int(zh.outputPerRun)} vs ${int(rust.outputPerRun)} per run`);
  setHTML("#anatomy", rows.map(x => `
    <div class="anatomy-row">
      <div class="anatomy-label" style="--c:${vmeta(x.v).c}"><i></i>${esc(vmeta(x.v).label)}</div>
      <div class="anatomy-track"><div class="anatomy-in" style="width:${x.s.inputPerRun / max * 100}%"></div><div class="anatomy-out" style="width:${x.s.outputPerRun / max * 100}%"></div></div>
      <div class="anatomy-total"><b>${int(x.s.tokensPerRun)}</b><small>${int(x.s.inputPerRun)} in · ${int(x.s.outputPerRun)} out</small></div>
    </div>`).join(""));
  const anatomyEl = $("#anatomy");
  if (anatomyEl) {
    anatomyEl.setAttribute("role", "img");
    anatomyEl.setAttribute("aria-label", "Tokens per run by surface. " + rows.map(x => `${vmeta(x.v).label}: ${int(x.s.inputPerRun)} input and ${int(x.s.outputPerRun)} output`).join("; "));
  }
  replayFills($("#anatomy"));
}

function renderTable() {
  const active = VARIANTS;
  const tasks = ALL_TASKS;
  const rows = tasks.map(task => {
    const s = {};
    active.forEach(v => { s[v] = stats(DATA.filter(r => r.task === task && r.variant === v)); });
    const kindRow = DATA.find(r => r.task === task);
    const zh = s.zh, rust = s.rust;
    return {
      task,
      kind: kindRow ? kindRow.kind : "",
      s,
      d: zh && rust ? pctChange(zh.tokensPerRun, rust.tokensPerRun) : null,
      dTok: zh && rust && zh.tokensPerRun != null && rust.tokensPerRun != null ? zh.tokensPerRun - rust.tokensPerRun : null
    };
  }).filter(x => active.some(v => x.s[v].tokensPerRun != null));
  rows.sort((a, b) => state.tableSort === "az" ? a.task.localeCompare(b.task) : (a.d == null ? 1e9 : a.d) - (b.d == null ? 1e9 : b.d));
  setText("#table-kicker", `${tasks.length} tasks · tokens per run`);
  setText("#table-stamp", `${tasks.length} tasks`);
  const head = `<caption class="sr-only">Tokens per run for every task. The lowest value in each row is marked; delta is Chinese minus Rust.</caption><thead role="rowgroup"><tr role="row"><th scope="col" role="columnheader">Task</th>${active.map(v => `<th scope="col" role="columnheader">${esc(vmeta(v).label)}<small>tok/run</small></th>`).join("")}<th scope="col" role="columnheader">&Delta; 中文 / Rust<small>tokens/run</small></th></tr></thead>`;
  const body = rows.map(x => {
    const values = active.map(v => x.s[v].tokensPerRun).filter(v => v != null);
    const best = values.length ? Math.min(...values) : null;
    const worst = values.length ? Math.max(...values) : null;
    const cells = active.map(v => {
      const val = x.s[v].tokensPerRun;
      const isBest = val != null && val === best;
      const isWorst = val != null && val === worst && worst !== best;
      const label = `${vmeta(v).label}: ${int(val)} tokens per run${isBest ? ", lowest in this row" : isWorst ? ", highest in this row" : ""}`;
      return `<td role="cell" data-label="${esc(vmeta(v).label)}" aria-label="${esc(label)}" class="${isBest ? "best" : isWorst ? "worst" : ""}"${isBest ? ' title="Lowest in this row"' : isWorst ? ' title="Highest in this row"' : ""}><b>${int(val)}</b></td>`;
    }).join("");
    const tokSign = x.dTok == null ? "" : x.dTok > 0 ? "+" : x.dTok < 0 ? "−" : "";
    const deltaLabel = x.d == null ? "No delta" : `Chinese minus Rust: ${signed1(x.d)}, ${tokSign}${int(Math.abs(x.dTok))} tokens per run`;
    return `<tr role="row"><td role="cell"><span class="task-cell"><b>${esc(x.task)}</b><small>${esc(x.kind)}</small></span></td>${cells}<td role="cell" data-label="Δ 中文 / Rust" aria-label="${esc(deltaLabel)}" class="delta ${x.d == null ? "flat" : x.d <= 0 ? "good" : "bad"}">${x.d == null ? "n/a" : `<b>${signed1(x.d)}</b><small>${tokSign}${int(Math.abs(x.dTok))} tok</small>`}</td></tr>`;
  }).join("");
  setHTML("#task-table", head + `<tbody role="rowgroup">${body}</tbody>`);
  const passLine = VARIANTS.map(v => {
    const s = variantStats(v);
    return `${vmeta(v).label} ${s.successes}/${s.runs} (${pct1(s.pass1)} first try)`;
  }).join(" · ");
  setHTML("#table-note", `Final pass: ${passLine}.`);
}

function renderEvidence() {
  const rows = taskAgg();
  const wins = rows.filter(x => x.d < 0).sort((a, b) => a.d - b.d).slice(0, 4);
  const losses = rows.filter(x => x.d > 0).sort((a, b) => b.d - a.d).slice(0, 4);
  const maxWin = Math.max(1, ...wins.map(x => Math.abs(x.d)));
  const maxLoss = Math.max(1, ...losses.map(x => Math.abs(x.d)));
  const row = (x, max, loss) => {
    const out = x.outRatio == null ? "" : x.outRatio >= 1.15 ? `${ratioText(x.outRatio)} less output` : x.outRatio <= 0.87 ? `${ratioText(1 / x.outRatio)} more output` : "";
    return `<div class="task-row ${loss ? "loss" : ""}" style="--c:${loss ? vmeta("rust").c : vmeta("zh").c}">
      <div class="task-name"><b>${esc(x.task)}</b><small>${esc(x.kind)}${out ? ` · ${esc(out)}` : ""}</small></div>
      <div class="task-track"><span class="task-fill" style="width:${Math.min(100, Math.abs(x.d) / max * 100)}%"></span></div>
      <div class="task-val"><b>${signed1(x.d)}</b><small>${int(x.zh.tokensPerRun)} vs ${int(x.rust.tokensPerRun)} tok</small></div>
    </div>`;
  };
  setHTML("#task-wins", wins.map(x => row(x, maxWin, false)).join(""));
  setHTML("#task-losses", losses.map(x => row(x, maxLoss, true)).join(""));
  const winCount = rows.filter(x => x.d < 0).length;
  setText("#win-stamp", `Top ${wins.length} of ${winCount} wins`);
  const rustRetries = wins.filter(x => x.rustRetry).length;
  const zhRetries = wins.filter(x => x.zhRetry).length;
  setHTML("#win-note", `Rust needed a second attempt on <b>${rustRetries}</b> of these ${wins.length}; Chinese needed ${zhRetries ? `<b>${zhRetries}</b>` : "none"} on these ${wins.length}.`);
  setHTML("#loss-note", `A retry can cost more than the source saved.`);
  replayFills($("#task-wins"));
  replayFills($("#task-losses"));
}

function renderMethod() {
  const raw = META.model || "unknown model";
  const seedText = seedLabel();
  const counts = kindCounts();
  setText("#meta-model", friendlyModel());
  setText("#meta-model-id", raw);
  setText("#meta-run", `${ALL_TASKS.length} tasks · ${seedText} · ${VARIANTS.length} surfaces`);
  setText("#meta-runs", `${DATA.length} runs`);
  setText("#footer-runs", String(DATA.length));
  setText("#count-scratch", String(counts.implement || 0));
  setText("#count-debug", String(counts.debug || 0));
  setText("#count-modify", String(counts.modify || 0));
  setText("#run-scratch", String(counts.implement || 0));
  setText("#run-debug", String(counts.debug || 0));
  setText("#run-modify", String(counts.modify || 0));
  setHTML("#overview-note", t("overview.note", { model: friendlyModel(), tasks: ALL_TASKS.length, seeds: seedText, surfaces: VARIANTS.length, scratch: counts.implement || 0, debug: counts.debug || 0, modify: counts.modify || 0 }));
  setText("#prov-summary", `${DATA.length} runs · ${ALL_TASKS.length} tasks × ${seedText} × ${VARIANTS.length} surfaces`);
  const zh = variantStats("zh");
  const rust = baseline();
  const d = pctChange(zh.tokensPerRun, rust.tokensPerRun);
  const out = outputRatio(zh, rust);
  const costD = pctChange(zh.costPerSuccess, rust.costPerSuccess);
  const inputD = pctChange(zh.inputPerRun, rust.inputPerRun);
  const cheaper = cheaperCount();
  const exRows = v => DATA.filter(r => r.variant === v && r.task !== "time_window");
  const exZh = stats(exRows("zh"));
  const exRust = stats(exRows("rust"));
  const exD = pctChange(exZh.tokensPerRun, exRust.tokensPerRun);
  const exOut = outputRatio(exZh, exRust);
  const tw = taskAgg().find(x => x.task === "time_window");
  if (d != null) {
    setHTML("#caveat-copy", `Chinese vs Rust: <span class="hl">${Math.abs(d).toFixed(1)}% ${d <= 0 ? "fewer" : "more"} tokens</span>, <span class="hl">${out == null ? "n/a" : out >= 1 ? ratioText(out) + " fewer" : ratioText(1 / out) + " more"} output tokens</span>, <span class="hl">${Math.abs(costD).toFixed(1)}% ${costD <= 0 ? "less" : "more"} cost per success</span>. The aggregate is driven by <b>time_window</b>${tw ? ` (${int(Math.abs(tw.dTok))} tokens/run)` : ""}; without it, totals are <b>${signed1(exD)}</b> while output is still <b>${ratioText(exOut)}</b> lower. <b>${cheaper}</b> of ${ALL_TASKS.length} tasks were cheaper in Chinese.`);
  } else {
    setText("#caveat-copy", "The gap is in output tokens and reliability, not raw input. Read it as one suite, not a universal verdict.");
  }
  const generated = META.generated ? new Date(META.generated * 1000).toLocaleString() : "n/a";
  setText("#generated", generated);
  setText("#generated-foot", generated);
}

function replayFills(root) {
  if (!root || !root.closest(".reveal.in")) return;
  const els = root.querySelectorAll(".duo-fill,.bar-fill,.anatomy-in,.anatomy-out,.task-fill");
  if (!els.length) return;
  els.forEach(el => { el.style.transition = "none"; el.style.transform = "scaleX(0)"; });
  requestAnimationFrame(() => {
    els.forEach(el => { el.style.transition = ""; el.style.transform = ""; });
  });
}

let soundOn = false;
let ambWant = false;
let audioCtx = null;
let pad = null;
function ensureAudio() {
  try {
    if (!audioCtx) {
      const C = window.AudioContext || window.webkitAudioContext;
      if (!C) return null;
      audioCtx = new C();
      audioCtx.master = audioCtx.createGain();
      audioCtx.master.gain.value = .9;
      audioCtx.master.connect(audioCtx.destination);
    }
    if (audioCtx.state === "suspended" || audioCtx.state === "interrupted") audioCtx.resume().catch(() => {});
    return audioCtx;
  } catch { return null; }
}
function tone(freq, dur = .06, vol = .02, type = "sine", delay = 0) {
  if (!soundOn) return;
  const c = ensureAudio();
  if (!c) return;
  try {
    const t = c.currentTime + delay;
    const o = c.createOscillator();
    const g = c.createGain();
    o.type = type;
    o.frequency.setValueAtTime(freq, t);
    g.gain.setValueAtTime(.0001, t);
    g.gain.exponentialRampToValueAtTime(vol, t + .012);
    g.gain.exponentialRampToValueAtTime(.0001, t + dur);
    o.connect(g);
    g.connect(c.master);
    o.start(t);
    o.stop(t + dur + .03);
  } catch {}
}
function ping(freq = 620, dur = .05, vol = .025) { tone(freq, dur, vol, "sine"); }
function sfx(name) {
  if (!soundOn) return;
  switch (name) {
    case "lang": tone(330, .18, .012, "sine"); tone(440, .22, .01, "sine", .05); break;
    case "nav": tone(220, .04, .008, "sine"); break;
    case "tab": tone(280, .04, .007, "sine"); break;
    case "copy": tone(420, .05, .009); tone(520, .07, .007, "sine", .05); break;
    case "run": tone(180, .12, .01, "triangle"); break;
    case "toggle": tone(260, .06, .009, "sine"); break;
    case "reveal": tone(110, .8, .009, "sine"); tone(164.81, .8, .007, "sine", .08); break;
  }
}
function startPad() {
  if (!soundOn || pad) return;
  const c = ensureAudio();
  if (!c) return;
  try {
    const out = c.createGain();
    out.gain.value = 0;
    out.connect(c.master);
    const f = c.createBiquadFilter();
    f.type = "lowpass";
    f.frequency.value = 520;
    f.Q.value = .6;
    f.connect(out);
    const lfo = c.createOscillator();
    const lg = c.createGain();
    lfo.frequency.value = .07;
    lg.gain.value = 130;
    lfo.connect(lg);
    lg.connect(f.frequency);
    lfo.start();
    const notes = [[65.41, "sine", -3], [98, "triangle", 3], [123.47, "sine", -2], [164.81, "triangle", 2]];
    pad = { out, f, lfo, oscs: [] };
    notes.forEach(([hz, type, det]) => {
      const o = c.createOscillator();
      o.type = type;
      o.frequency.value = hz;
      o.detune.value = det;
      o.connect(f);
      o.start();
      pad.oscs.push(o);
    });
    out.gain.linearRampToValueAtTime(.018, c.currentTime + 3.6);
  } catch { pad = null; }
}
function stopPad(fade = 1.1) {
  if (!pad || !audioCtx) return;
  const p = pad;
  const c = audioCtx;
  pad = null;
  try {
    const t = c.currentTime;
    p.out.gain.cancelScheduledValues(t);
    p.out.gain.setValueAtTime(Math.max(p.out.gain.value, .0001), t);
    p.out.gain.linearRampToValueAtTime(.0001, t + fade);
    setTimeout(() => {
      try { p.oscs.forEach(o => o.stop()); p.lfo.stop(); } catch {}
      try { p.out.disconnect(); p.f.disconnect(); } catch {}
    }, fade * 1000 + 80);
  } catch {}
}
function applySound(on) {
  soundOn = on;
  const b = $("#sound-toggle");
  const a = $("#amb-toggle");
  if (b) {
    b.setAttribute("aria-pressed", String(on));
    b.title = on ? "Sound on" : "Sound off";
    b.setAttribute("aria-label", on ? "Disable interface sound" : "Enable interface sound");
  }
  if (a) {
    a.disabled = !on;
    a.setAttribute("aria-pressed", String(on && ambWant));
    a.setAttribute("aria-label", on && ambWant ? "Music on" : "Music off");
    a.title = on && ambWant ? "Music on" : "Music off";
  }
  try { localStorage.setItem("xuan:sound", on ? "1" : "0"); } catch {}
  if (!on) stopPad(.45);
}
function initSound() {
  let saved = true, savedAmb = true;
  try {
    const raw = localStorage.getItem("xuan:sound");
    if (raw !== null) saved = raw === "1";
    const rawAmb = localStorage.getItem("xuan:amb");
    if (rawAmb !== null) savedAmb = rawAmb === "1";
  } catch {}
  ambWant = savedAmb;
  applySound(saved);
  $("#sound-toggle")?.addEventListener("click", () => {
    const on = !soundOn;
    applySound(on);
    sfx("toggle");
    if (on && ambWant) startPad();
  });
  $("#amb-toggle")?.addEventListener("click", () => {
    if (!soundOn) return;
    ambWant = !ambWant;
    try { localStorage.setItem("xuan:amb", ambWant ? "1" : "0"); } catch {}
    if (ambWant) startPad(); else stopPad();
    applySound(soundOn);
    sfx("toggle");
  });
  if (soundOn && ambWant) {
    const arm = () => startPad();
    addEventListener("pointerdown", arm, { once: true, capture: true });
    addEventListener("keydown", arm, { once: true, capture: true });
  }
  document.addEventListener("visibilitychange", () => {
    if (!audioCtx) return;
    if (document.hidden) { stopPad(.25); audioCtx.suspend().catch(() => {}); }
    else if (soundOn) audioCtx.resume().catch(() => {});
  });
  addEventListener("pagehide", () => { stopPad(.05); try { audioCtx?.close(); } catch {} });
}

function setMenu(open) {
  const menu = $("#mobile-nav");
  const btn = $("#menu-btn");
  const ico = $("#menu-icon");
  if (!menu || !btn) return;
  menu.hidden = !open;
  btn.setAttribute("aria-expanded", String(open));
  ico?.setAttribute("href", open ? "#i-close" : "#i-menu");
}
function initMenu() {
  $("#menu-btn")?.addEventListener("click", () => {
    const open = $("#mobile-nav").hidden;
    setMenu(open);
    sfx("nav");
  });
  $$("#mobile-nav a").forEach(a => a.addEventListener("click", () => setMenu(false)));
  document.addEventListener("click", e => {
    const menu = $("#mobile-nav");
    const btn = $("#menu-btn");
    if (menu && btn && !menu.hidden && !menu.contains(e.target) && !btn.contains(e.target)) setMenu(false);
  });
  document.addEventListener("keydown", e => {
    if (e.key === "Escape" && !$("#mobile-nav").hidden) { setMenu(false); $("#menu-btn").focus(); }
  });
}

function initControls() {
  $("#surface-tabs").addEventListener("click", e => {
    const btn = e.target.closest("[data-surface]");
    if (btn) selectSurface(btn.dataset.surface);
  });
  $("#surface-tabs").addEventListener("keydown", e => {
    const tabs = $$("[data-surface]");
    const i = tabs.indexOf(document.activeElement);
    if (i < 0) return;
    let j = i;
    if (e.key === "ArrowRight" || e.key === "ArrowDown") j = (i + 1) % tabs.length;
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") j = (i - 1 + tabs.length) % tabs.length;
    else if (e.key === "Home") j = 0;
    else if (e.key === "End") j = tabs.length - 1;
    else return;
    e.preventDefault();
    tabs[j].focus();
    selectSurface(tabs[j].dataset.surface);
  });
  $$("[data-metric]").forEach(btn => btn.addEventListener("click", () => {
    state.metric = btn.dataset.metric;
    $$("[data-metric]").forEach(b => {
      b.classList.toggle("on", b === btn);
      b.setAttribute("aria-pressed", String(b === btn));
    });
    renderSurfaceBars();
    sfx("tab");
  }));
  $("#view-toggle").addEventListener("click", () => {
    state.view = state.view === "delta" ? "absolute" : "delta";
    renderSurfaceBars();
    sfx("tab");
  });
  $("#table-sort").addEventListener("change", e => {
    state.tableSort = e.target.value;
    renderTable();
    sfx("tab");
  });
  $("#copy-code").addEventListener("click", async () => {
    const btn = $("#copy-code");
    const text = EXAMPLES[state.surface].code;
    let copied = false;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch {
      try {
        const ta = document.createElement("textarea");
        ta.value = text;
        ta.setAttribute("readonly", "");
        ta.style.position = "fixed";
        ta.style.top = "-1000px";
        document.body.appendChild(ta);
        ta.select();
        copied = document.execCommand("copy");
        ta.remove();
      } catch {}
    }
    if (copied) {
      btn.innerHTML = icon("i-check") + "<span>Copied</span>";
      btn.classList.add("copied");
      sfx("copy");
    } else {
      btn.innerHTML = "<span>Copy failed</span>";
      sfx("toggle");
    }
    setTimeout(() => {
      btn.innerHTML = icon("i-copy") + "<span>Copy</span>";
      btn.classList.remove("copied");
    }, 1600);
  });
  $("#run-sample").addEventListener("click", () => {
    const out = $("#sample-output");
    const x = EXAMPLES[state.surface];
    out.classList.add("on");
    out.innerHTML = `<span class="dim">$ ${esc(x.cmd)}</span><br><span class="out">${esc(x.output).replace(/\n/g, "<br>")}</span>`;
    setText("#run-note", "sample output from the checked-in example · not executed in your browser");
    sfx("run");
  });
}

function initScroll() {
  const bar = $("#progress-bar");
  const topbar = $("#topbar");
  const sections = $$("main section[id]");
  const links = $$("[data-section]");
  function onScroll() {
    const max = document.documentElement.scrollHeight - innerHeight;
    bar.style.width = (max > 0 ? Math.min(100, scrollY / max * 100) : 0) + "%";
    topbar.classList.toggle("scrolled", scrollY > 24);
    let current = "";
    for (const s of sections) if (s.getBoundingClientRect().top < innerHeight * .38) current = s.id;
    const currentLink = current === "overview" ? "hero" : current;
    links.forEach(a => {
      if (a.dataset.section === currentLink) a.setAttribute("aria-current", "true");
      else a.removeAttribute("aria-current");
    });
  }
  addEventListener("scroll", onScroll, { passive: true });
  onScroll();
  const io = new IntersectionObserver(entries => {
    entries.forEach(e => { if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); } });
  }, { threshold: .12, rootMargin: "0px 0px -8% 0px" });
  let i = 0;
  $$(".reveal:not(.in)").forEach(el => {
    el.style.transitionDelay = `${(i++ % 3) * 55}ms`;
    io.observe(el);
  });
}

function initHeroCode() {
  const el = $("#hero-code");
  if (el) el.innerHTML = highlight(EXAMPLES.zh.code.split("\n").slice(0, 8).join("\n"));
}

function renderTaskCompare() {
  const z = TASK_CODE.zh;
  const r = TASK_CODE.rust;
  const zl = z.trim().split("\n").length;
  const rl = r.trim().split("\n").length;
  setHTML("#cmp-zh-code", highlight(z));
  setHTML("#cmp-rust-code", highlight(r));
  const tw = taskAgg().find(x => x.task === "time_window");
  if (!tw) return;
  const zAttempts = Math.max(1, ...DATA.filter(x => x.task === "time_window" && x.variant === "zh").map(x => x.attempts || 1));
  const rAttempts = Math.max(1, ...DATA.filter(x => x.task === "time_window" && x.variant === "rust").map(x => x.attempts || 1));
  setText("#cmp-zh-meta", `${zl} lines · ${int(tw.zh.tokensPerRun)} tok/run`);
  setText("#cmp-rust-meta", `${rl} lines · ${int(tw.rust.tokensPerRun)} tok/run`);
  setText("#cmp-stamp", `Rust ${rAttempts} ${rAttempts === 1 ? "attempt" : "attempts"} · Xuan ${zAttempts}`);
  setText("#cmp-note", `Both passed. Rust needed ${rAttempts} ${rAttempts === 1 ? "attempt" : "attempts"}; Xuan ${zAttempts}. The token totals include retries.`);
}

function renderAll() {
  renderHero();
  renderKpis();
  renderHeadline();
  renderSurfaceBars();
  renderAnatomy();
  renderTable();
  renderEvidence();
  renderTaskCompare();
  renderMethod();
}

function init() {
  try {
    const blob = new Blob([JSON.stringify(META, null, 2)], { type: "application/json" });
    $("#download").href = URL.createObjectURL(blob);
  } catch {}
  renderSurfaceTabs();
  renderExample();
  initHeroCode();
  initSound();
  initGate();
  initMenu();
  initControls();
  renderAll();
  initScroll();
  document.addEventListener("click", e => {
    if (e.target.closest("[data-section], .intro-cue, .scroll-cue")) sfx("nav");
  });
}
init();

</script>
</body>
</html>
"####;

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record {
            task: "demo</script>".to_string(),
            kind: "implement".to_string(),
            variant: "en".to_string(),
            run: 1,
            provider: "mock".to_string(),
            model: "fixture".to_string(),
            success: true,
            compile_ok: true,
            rustc_ok: true,
            tests_ok: true,
            attempts: 1,
            input_tokens: 10,
            output_tokens: 5,
            cost_usd: None,
            elapsed_ms: 100,
            generation_ms: 10,
            tool_calls: 0,
            error: None,
        }
    }

    #[test]
    fn dashboard_is_self_contained_and_escapes_script_closers() {
        let html = render(&[record()], "mock", "fixture");
        assert!(html.contains("Xuan"));
        assert!(html.contains("玄"));
        assert!(html.contains("demo<\\/script>"));
        assert_eq!(html.matches("</script>").count(), 2);
        assert!(!html.contains("data:image/png"));
    }

    #[test]
    fn dashboard_embeds_live_provider_metadata() {
        let html = render(&[record()], "api", "model-x");
        assert!(html.contains("\"provider\":\"api\""));
        assert!(html.contains("\"model\":\"model-x\""));
    }

    #[test]
    fn dashboard_marks_agent_sessions() {
        let html = render(&[record()], "agent", "model-x");
        assert!(html.contains("Xuan"));
    }
}
