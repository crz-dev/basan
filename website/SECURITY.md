# Security

## Scope

The site is a static, single-file showcase. There is no backend, login, database,
file upload, form submission, cookie, analytics, or server-side code. GitHub Pages serves `website/index.html` over HTTPS after the
site validator passes.

## Threat model

- XSS through text inserted into `innerHTML`.
- Supply-chain compromise through remote scripts, styles, fonts, or images.
- Data exfiltration through `fetch`, XHR, WebSocket, beacons, or hidden frames.
- Clickjacking, MIME sniffing, referrer leakage, or permission abuse on a future
  domain.
- A tampered release asset reaching users.

## Invariants

- One self-contained HTML file. No external resource references.
- No network APIs, analytics, trackers, third-party embeds, or service workers.
- No secrets, tokens, credentials, or personal data in the file or repository.
- Treat embedded JSON as data. Escape dynamic text with `esc` before
  inserting it into `innerHTML`.
- No `eval`, `new Function`, `document.write`, `javascript:` URLs, or inline
  event-handler attributes.
- External links use HTTPS, `target="_blank"`, and
  `rel="noopener noreferrer"`.
- `localStorage` is limited to display preferences (language, sound).
- `node website/tools/check-site.mjs` must keep passing before a release.

## Current mitigations

`index.html` includes a restrictive CSP meta tag:

```text
default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline';
img-src data:; font-src data:; connect-src 'none'; object-src 'none';
base-uri 'none'; form-action 'none'
```

It also sets `<meta name="referrer" content="no-referrer">`. The inline policy is
a backstop: it blocks remote loads, connections, plugins, and form posts even if
a future edit accidentally adds one. A meta policy cannot set `frame-ancestors`,
HSTS, or other response headers.

## Future domain headers

When the site gets a domain, serve the same file over HTTPS with these response
headers. They are stricter than the meta tag and cover clickjacking and transport.

| Header | Value |
|---|---|
| `Content-Security-Policy` | `default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'` |
| `Strict-Transport-Security` | `max-age=31536000; includeSubDomains` |
| `X-Content-Type-Options` | `nosniff` |
| `Referrer-Policy` | `no-referrer` |
| `Permissions-Policy` | `camera=(), microphone=(), geolocation=(), payment=(), usb=()` |
| `Cross-Origin-Opener-Policy` | `same-origin` |
| `Cross-Origin-Resource-Policy` | `same-origin` |
| `Content-Type` | `text/html; charset=utf-8` |

`X-Frame-Options: DENY` is optional legacy defense; `frame-ancestors` is the
modern control.

The inline script currently requires `'unsafe-inline'`. If the project later
adopts a build step, switch to hashes or nonces and drop `'unsafe-inline'`.

## GitHub release assets

GitHub release downloads do not apply custom HTTP headers. The meta CSP and the
self-contained-file invariant still apply. Do not upload sidecar assets or rely
on a CDN for a release.

## Reporting

Report a suspected vulnerability through the language repository's GitHub issue
tracker or security advisory channel. Do not publish exploit details before a fix
is available.
