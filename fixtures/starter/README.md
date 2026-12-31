# Starter pack fixture

`names.txt` has a line for each skill of the starter pack: its collection, the commit it was read at, its name, and after the colon every other skill of that collection that its files name.
`sh scripts/starter-names.sh >fixtures/starter/names.txt` writes it, by registering each whole collection at the pack's commit and searching the texts.
It holds names only; the texts stay in their own repositories.
