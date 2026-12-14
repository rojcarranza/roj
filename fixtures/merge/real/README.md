# Real merge cases

Each numbered folder holds one skill file as two people edited it apart, taken from a merge commit in the public skills repository [rojcarranza/agent-skills-work](https://github.com/rojcarranza/agent-skills-work).
`base` is the file at the merge base, `mine` at the first parent and `theirs` at the second parent; `path` names the file inside its skill folder.
The files keep no extension so documentation checks leave their text as it was.
`crates/roj/tests/cli/merge_oracle.rs` registers `base`, puts `mine` in the working copy, commits `theirs` upstream, and checks that `roj update` writes exactly what `git merge-file` gives for the same three files.
Case 01 is a real conflict, so the check is that the update writes nothing.

| Case | File | Base | Mine | Theirs | Merge |
| --- | --- | --- | --- | --- | --- |
| 01 | `skills/roj-code-review-pr-fast/SKILL.md` | `ef3eeee17be2` | `03e0ba0da52f` | `91ce90e24fe6` | `c16bb1dee726` |
| 02 | `skills/roj-investigate-issue/SKILL.md` | `ef3eeee17be2` | `96ac46d12a97` | `7dd5b5b62a47` | `91a38836938c` |
| 03 | `skills/roj-soundboarding/SKILL.md` | `ef3eeee17be2` | `96ac46d12a97` | `7dd5b5b62a47` | `91a38836938c` |
| 04 | `skills/roj-explain-feature-changes/references/output-template.md` | `79f8d5d80312` | `90978d6b03f4` | `8600e6475505` | `6a693133ed30` |
| 05 | `skills/roj-explain-feature-changes/references/tracing.md` | `79f8d5d80312` | `90978d6b03f4` | `8600e6475505` | `6a693133ed30` |
| 06 | `skills/roj-explain-logic/SKILL.md` | `79f8d5d80312` | `90978d6b03f4` | `8600e6475505` | `6a693133ed30` |
| 07 | `skills/roj-tour-codebase/SKILL.md` | `79f8d5d80312` | `90978d6b03f4` | `8600e6475505` | `6a693133ed30` |

The files are copied unchanged under the source repository's MIT licence:

> Copyright (c) 2026 Roj Carranza
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
> IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
