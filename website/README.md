# Basan website

`index.html` is the public, single-file product showcase for **Basan** — a verified micro-module language that compiles to drop-in, zero-dependency Rust (`basan verify` via Tier-1 Z3 + Tier-2 shrinking fuzzer, `basan emit`, and live LSP counterexamples).

There is no build step, backend, package manager, or external asset. Open `index.html` directly or serve it locally:

```sh
cd website
node tools/check-site.mjs
python -m http.server 8080 --bind 127.0.0.1
# Open http://127.0.0.1:8080/
```

## Design

*Básanos* is Greek for touchstone. In Ovid's telling (*Metamorphoses* II),
Hermes makes Battus swear to keep a secret, returns in disguise to test him, and
turns him into the touchstone when he breaks his word. The page tells Basan as
that story: the oath (`requires` / `ensures`), the disguised test, the wound (a
counterexample), Athena (Z3 proof), Herakles (2,000 fuzz trials) and the forge
(`basan emit`).

- One fixed WebGL2 canvas shows the sculptures. Each has a cutout photograph and
  a normal/depth map in `#basan-statues`, so the visitor's pointer lights the
  marble. `ACTS` in the app script places a sculpture for each section.
- The mouse wheel glides (`Smooth scrolling` in the app script). Touch, keyboard,
  the scroll bar and reduced motion keep native scrolling.
- Verdict colours: proved is gold, checked is bronze green, falsified is red.
  Each verdict is always written out too.
- `#basan-specimens` holds module sources with verbatim `verify`, `--json` and
  `emit` output. Regenerate it from the compiler; do not edit it by hand.

## Credits and licences

- **Music** (`#basan-music`): "The Ancient Legend" by Vitalezzz, CC0,
  https://opengameart.org/content/the-ancient-legend. Starts when the visitor
  clicks through the entrance screen, because browsers block sound before a click.
  Loudness-normalised and re-encoded as MP3. Interface sounds are synthesised.
- **Sculpture photographs**: The Metropolitan Museum of Art Open Access, CC0.
  Accession numbers 13.231.2, 2012.22, 25.116, 24.97.15, 27.122.18, 1992.180.2.
- **Commissioner** and **Martian Mono**: SIL Open Font License 1.1, subset.

## Deployment

The [Pages workflow](../.github/workflows/pages.yml) validates the site on
pushes to `main` that change `website/` or the workflow itself. It publishes
only `index.html` to [GitHub Pages](https://crz-dev.github.io/basan/).
To redeploy, run **Deploy Basan website** from the Actions tab on `main`.

See the [language specification](../docs/SPEC.md) and
[benchmark results](../docs/RESULTS.md) for project documentation.
