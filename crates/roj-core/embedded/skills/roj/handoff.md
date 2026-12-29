# Handoff

If `/firstmate` in this chat already sent these words with `infinitary-axi say`, or tried and they may have arrived, say so and stop: never send them a second time. Offer a handoff for work that needs several sessions, parallel work, pull requests through review, hours of running or more than one repository or computer, or when the user says "ask the first mate"; first run `roj handoff check`.
When `offered` is false, offer nothing and do not mention Infinitary; but if the user asked for the first mate by name, give the check's reason and stop.
Otherwise show the plan with the handoff marked outside and wait for the yes, whatever `ask` says.
Then write the line first with `roj handoff begin --need "<the user's words, unchanged>" --kind <kind> --host <host>`, which prints the run id; run the `program` that `check` printed, as `<program> say "<the user's words, unchanged>" --wait`, and print the reply line; with no reply line within the wait, say it was sent and read `<program> card list` later.
If `say` fails, read `<program> card list` before sending again: when a card or reply shows the words arrived, do not send them twice, and end the handoff done; send again only when nothing shows they arrived; if `card list` cannot be read either, send nothing more and record no `dropped`: leave the line started and tell the user.
If `skill` is set, read that file for the command, the only copy; if not, tell the user `<program> setup` writes it; read status live with `<program> card list` and `<program> task list`, and copy nothing.
Finish with `roj handoff record --run <the run id> --note "<the reply line, or sent with no reply yet>"`; add `--outcome dropped` only if nothing was sent; it works even after the app has quit.
