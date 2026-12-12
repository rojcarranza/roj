# Diagrams
Each diagram in the documents is an SVG file here, so it shows on any page that renders images, including GitHub mobile, which does not draw Mermaid.
The `.mmd` file beside each SVG is its source.
To redraw one after editing its source, run `mmdc -i name.mmd -o name.svg -b white -c docs/diagrams/config.json`, where the config sets `htmlLabels` to false so the text stays real SVG text.
