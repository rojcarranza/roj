# Diagrams
Each diagram in the documents is an SVG file here, so it shows on any page that renders images, including GitHub mobile, which does not draw Mermaid.
The `.mmd` file beside each SVG is its source.
To redraw one after editing its source, run `mmdc -i name.mmd -o name.svg -b white -c config.json` from this folder.
The config sets `htmlLabels` to false so the text stays real SVG text, and `useMaxWidth` to false so each drawing carries its own width and height instead of stretching to the page column.
It also sets `themeCSS` so edge-label boxes are opaque, because the default draws them half transparent and lines then show through the words.
