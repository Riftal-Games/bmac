---
name: run-milestone
description: Run tasks one after another until the milestone is done or blocked. Usage: /run-milestone M1
---
Loop the run-task skill over the milestone's tasks in dependency order.
Stop when: all are done, one is blocked, or a human checkpoint from docs/PLAN.md is reached.
At the end, write a short demo note in docs/STATUS.md: what works now, how to try it, what is next. Then tell Nasir.
