# giallo, as used by doqup

This is [giallo](https://github.com/getzola/giallo) 0.6.0 from crates.io, under
the EUPL 1.2 (`LICENSE`), which allows use in a work under the GPLv3. Its
benches, examples, tools and built-in grammars are left out. The changes are
marked `doqup:`.

- Rules that keep pushing each other without moving forward looped forever,
  taking ever more memory (GitHub's Antlers grammar does this). After 200 such
  steps, the rest of the line is left as it is.
- A `match` rule that matched the empty string ended the line's highlighting,
  as in VS Code. Two dozen of GitHub's grammars have such rules (`(|false|true)`
  and the like), among them Assembly, GraphQL and Visual Basic .NET. These
  patterns now look for a match that is not empty (`Pattern::not_empty`).
  Should one still turn up, highlighting goes on after the next character.
