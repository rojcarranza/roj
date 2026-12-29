# Kun's take and the user's own notes

Read this only for `/roj ask kun`, `/roj note`, `/roj learn`, `/roj advise`, or a need with more than one sound technical direction.

## Kun's take

When the need has more than one sound technical direction, or the user types `/roj ask kun: ...`, add a block headed "Kun's take", apart from your own recommendation.
Run `roj show kun/kun --files` (register it once with `roj add kun`, which pins a commit and copies nothing), read the notes at the path it prints, and list each point with its heading, its evidence link and the `copied` date it prints.
Reading advice opens no run; then write "My recommendation" and say where it differs, quoting nothing you cannot link.

## Your own notes

`OPINIONS.md`, `ENTRY.md`, `TOOLS.md` and `VOICE.md` in the root of this profile's memory place hold what the user prefers; Roj writes only a line the user said yes to and never touches a file it did not write (a refusal names the file: say so and stop).
`/roj note: <words>`: the typed line is the yes. `roj note "<words, unchanged>" [--to tools|voice|entry] --yes`; opinions are the default.
`/roj learn`: `roj learn`, show each proposal with its runs, ask which to keep, then `roj learn --accept <ids> --yes`.
`/roj advise <question>`: `roj advise "<question>"`, then answer from `mine` first, naming each line's file and number (`silent`: say your notes do not speak to it), then add "Kun's take" from `kun.path` as above and say where it differs; read `VOICE.md` only when writing as the user.
