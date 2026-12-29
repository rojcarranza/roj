# Tools

`roj tool list` shows registered tools; Roj installs and updates none.
Start one with `roj run [--run <id>] [--step <n>] <tool> [arguments]`; add `--run` and `--step` when a ledger step names it, and put them before the tool, because everything after it goes to the tool.
Roj passes your arguments as given, through no shell, and returns the tool's output and exit code unchanged; it keeps a capped copy on the ledger and counts the tool in the journal.
It refuses a name that is not registered, a script not allowed at this version, and a tool or step that acts outside this machine while the plan has no yes, and names the next step.
Show the user what a refusal asks for and wait; never start the program yourself to get round it (it would work, unrecorded, behind only the host's own permission prompt).
Where there is no terminal, the host may offer Roj's `run` tool (the `mcp` mode): the same, but it refuses every tool or step that acts outside this machine.
