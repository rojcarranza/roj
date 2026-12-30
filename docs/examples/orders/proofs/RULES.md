# Rules

The rules this project's code must always hold. `verify-code` checks each one.

Commit proofs/: yes

| Rule | In plain words | Tool | Covers | Checked |
|---|---|---|---|---|
| R1 | An order goes to the warehouse at most once. | TLA+ | src/shop/*.java | - |
| R2 | A paid order that was not cancelled does reach the warehouse. | TLA+ | src/shop/*.java | - |
| R3 | An order goes to the warehouse only after it is paid. | TLA+ | src/shop/*.java | - |
| R4 | A cancelled order never goes to the warehouse. | TLA+ | src/shop/*.java | - |
