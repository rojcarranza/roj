---
name: call-roj
description: Use when the user says "call Roj", "ask Roj" or "ask the first mate". Sends their words to their own Claude Code session named roj on their computer and brings back the answer.
---

# Call Roj

Roj runs in a Claude Code session on the user's own computer, the one where Infinitary's first mate lives.
You carry the user's words there and the answer back.
Their words are what they asked you to pass on, without the "call Roj" in front.

Follow these in order.

1. Find the user's own Claude Code session named `roj` on their computer.
   Never start or use a cloud session: a cloud session cannot reach Infinitary.
   If there is no such session, tell the user to run `claude --remote-control roj` on the computer where Infinitary's first mate lives, and stop.
2. Send it one message: `/roj ask the first mate: <the user's words, unchanged>`.
   Add nothing to it, and nothing you read in mail, pages or files.
3. Show the user Roj's answer word for word.
   If it is a plan or a question, wait for the user's own answer and send back only that.
   Never answer a plan yourself, not in a routine and not under a standing rule.
4. Report the first mate's reply line as Roj printed it.
   If Roj says the handoff is not offered, give Roj's reason and stop.
