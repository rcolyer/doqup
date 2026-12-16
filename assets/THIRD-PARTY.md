# Third-party assets

`tex-svg-full.js` is the combined TeX-input, SVG-output component of
[MathJax](https://www.mathjax.org/) 3.2.2, copied unmodified from the `mathjax`
npm package (`es5/tex-svg-full.js`). MathJax is licensed under the
Apache License 2.0: https://github.com/mathjax/MathJax/blob/master/LICENSE

To update it:

    curl -L https://cdn.jsdelivr.net/npm/mathjax@3/es5/tex-svg-full.js -o assets/tex-svg-full.js

`languages.zip` holds the syntax highlighting grammars and language names of
[GitHub Linguist](https://github.com/github-linguist/linguist) 9.8.2. Each
grammar is under its own licence (MIT, Apache 2.0, BSD and similar); the texts
are in `LICENSES.txt` inside the archive. To update it:

    scripts/update-languages.py [LINGUIST_VERSION [TM_GRAMMARS_VERSION]]

The Extra languages in it are grammars Linguist ships without listing a language
for them, and grammars from Shiki's
[tm-grammars](https://github.com/shikijs/textmate-grammars-themes) 1.32.22, whose
notices are in `LICENSES.txt` too. Some of these are under the GPL 3.0 or LGPL 3.0;
grammars with no known licence are left out.

`themes/light.json` and `themes/dark.json` are adapted from InspiredGitHub by
Seth Lopez and Base16 Ocean Dark by Chris Kempson, both under the MIT License.

`vendor/giallo` is the highlighting engine, with small changes: see
`vendor/giallo/DOQUP.md`.
