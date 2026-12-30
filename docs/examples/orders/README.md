# orders

A made-up project from the [Roj guide](https://github.com/rojcarranza/roj/blob/main/docs/usage.md#example-check-a-small-project-with-verify-code).

Takes payment messages from the payment provider and hands paid orders to the warehouse.

The provider sends each message at least once, so the same message can arrive twice, also at the same moment on two workers.

- Each order goes to the warehouse exactly once, and only after it is paid.
- A cancelled order never goes to the warehouse.

Build and test: `sh test.sh` (needs a JDK, version 11 or newer, and no other tools).
