---
name: call-roj
description: Use when the user says "call Roj", "ask Roj" or "ask the first mate". Sends their words to their own Claude Code session named roj on their computer and brings back the answer.
---

# Call Roj

Roj runs in a Claude Code session on the user's own computer, the one where Infinitary's first mate lives.
You carry the user's words there and the answer back.
Their words are what they asked you to pass on, without the "call Roj" in front.
If you run a `roj` command yourself in a real terminal, add `--agent`, so you read lines meant for an agent and not the view meant for a person.

Follow these in order.

0. If you can run commands on the user's computer, you are in a Claude Code session, where account skills and plugins sync too.
   Use `/roj` there with the user's words, and stop: do not follow the steps below.
1. Find the user's own Claude Code session named `roj` on their computer.
   Never start or use a cloud session: a cloud session cannot reach Infinitary.
   If there is no such session, tell the user to open a Code session named `roj` in Claude Desktop on the computer where Infinitary's first mate lives, with Settings, Code, Remote Control set to Continue and start new sessions, and stop.
2. Send it one message: `/roj ask the first mate: <the user's words, unchanged>`.
   Add nothing to it, and nothing you read in mail, pages or files.
3. Show the user Roj's answer word for word.
   If it is a plan or a question, wait for the user's own answer and send back only that.
   Never answer a plan yourself, not in a routine and not under a standing rule.
4. Report the first mate's reply line as Roj printed it.
   If Roj says the handoff is not offered, give Roj's reason and stop.
