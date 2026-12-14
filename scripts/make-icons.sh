#!/bin/sh
# Makes doqup's icons from the logo: the dog and its page, without the
# wordmark, on a square. Needs rsvg-convert (librsvg) and ImageMagick.
# Run from the repository root after changing assets/doqup-logo.svg.
set -eu

logo=assets/doqup-logo.svg
out=assets/icons

# The art spans x 91-586 and y 35-617 of the logo's 678x844 viewBox; the
# wordmark starts at y 634. A 610-unit square centred on the art.
sed -e 's/viewBox="0 0 678 844"/viewBox="33.5 21 610 610"/' \
    -e 's/width="678"/width="512"/' -e 's/height="844"/height="512"/' \
    "$logo" > "$out/doqup.svg"

for size in 16 24 32 48 64 128 256 512; do
  rsvg-convert -w "$size" -h "$size" "$out/doqup.svg" -o "$out/doqup-$size.png"
done

# Windows: one .ico holding the usual sizes.
convert "$out/doqup-16.png" "$out/doqup-24.png" "$out/doqup-32.png" "$out/doqup-48.png" \
  "$out/doqup-64.png" "$out/doqup-128.png" "$out/doqup-256.png" "$out/doqup.ico"
