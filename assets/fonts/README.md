# Bundled fonts

Three open-source font families are bundled as small subsets so the app and the website never fetch fonts at runtime. All three are licensed under the SIL Open Font License 1.1; the full license texts sit next to the font files as `OFL-Caveat.txt`, `OFL-Newsreader.txt` and `OFL-NotoSerifSC.txt`.

| File | Family | Source | Used for |
|---|---|---|---|
| `caveat-signature.ttf` / `.woff2` | Caveat | Caveat (OFL-1.1), subset of glyphs `QYsysyqServe thepol` | Signature `QY` in the app, `QY` wordmark and author signature on the website |
| `newsreader-latin.ttf` / `.woff2` | Newsreader | Newsreader 16pt Latin subset (OFL-1.1) | English headings, `RECFrame` wordmark, version label, ASCII and numeric labels |
| `noto-serif-sc-regular.ttf`, `noto-serif-sc-semibold.ttf` | RECFrame Serif | Noto Serif SC (OFL-1.1) static instances at wght 400 / 600, renamed for the app | Chinese headings and body text in the Windows settings window |
| `noto-serif-sc-site.woff2` | Noto Serif SC | Noto Serif SC (OFL-1.1) variable subset | Chinese headings and body text on the website |

The `.ttf` files are compiled into the Windows executable with `include_bytes!`; the `.woff2` files are copied to `web/assets/fonts/` and loaded through local `@font-face` rules. No external font service is contacted.

Font roles and size scale are specified in `docs/design-system.md`.