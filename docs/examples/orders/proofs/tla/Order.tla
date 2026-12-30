------------------------------- MODULE Order -------------------------------
\* One order, as src/shop/PaymentHandler.java handles it. Orders share no state.
\* swap, read, ship and write are one step each: nothing holds two of them together.
EXTENDS Naturals

CONSTANTS
  Workers,      \* workers that may call paid() at once
  Crashes,      \* how often a worker may stop in the middle
  MaxSends,     \* deliveries of the message, beyond those needed until one is handled
  CheckState,   \* TRUE is the code: paid() returns unless the order was NEW or is PAID
  Resume,       \* TRUE is the code: an order found PAID is carried on
  MessageOnly   \* TRUE is the code: only paid() calls the warehouse

VARIABLES state, pc, paid, handled, sends, crashes, ships, cancelled
vars == <<state, pc, paid, handled, sends, crashes, ships, cancelled>>

Init == /\ state = "NEW" /\ pc = [w \in Workers |-> "idle"]
        /\ paid = FALSE /\ handled = FALSE /\ sends = 0 /\ crashes = 0
        /\ ships = 0 /\ cancelled = FALSE

Goto(w, label) == pc' = [pc EXCEPT ![w] = label]
Inc(n, max) == IF n < max THEN n + 1 ELSE n

\* The provider sends at least once: again and again until one call of paid() returns.
Deliver(w) == /\ pc[w] = "idle" /\ (~handled \/ sends < MaxSends)
              /\ paid' = TRUE /\ sends' = Inc(sends, MaxSends) /\ Goto(w, "swap")
              /\ UNCHANGED <<state, handled, crashes, ships, cancelled>>

\* store.swap(order, NEW, PAID)
Swap(w) == /\ pc[w] = "swap"
           /\ IF state = "NEW" THEN state' = "PAID" /\ Goto(w, "ship")
                               ELSE UNCHANGED state /\ Goto(w, "read")
           /\ UNCHANGED <<paid, handled, sends, crashes, ships, cancelled>>

\* store.read(order) != PAID, then return
Read(w) == /\ pc[w] = "read"
           /\ IF (Resume /\ state = "PAID") \/ ~CheckState
              THEN Goto(w, "ship") /\ UNCHANGED handled
              ELSE Goto(w, "idle") /\ handled' = TRUE
           /\ UNCHANGED <<state, paid, sends, crashes, ships, cancelled>>

\* warehouse.ship(order)
Ship(w) == /\ pc[w] = "ship" /\ ships' = Inc(ships, 2) /\ Goto(w, "write")
           /\ UNCHANGED <<state, paid, handled, sends, crashes, cancelled>>

\* store.write(order, SHIPPED), then return
Write(w) == /\ pc[w] = "write" /\ state' = "SHIPPED" /\ handled' = TRUE /\ Goto(w, "idle")
            /\ UNCHANGED <<paid, sends, crashes, ships, cancelled>>

Crash(w) == /\ pc[w] # "idle" /\ crashes < Crashes /\ crashes' = crashes + 1 /\ Goto(w, "idle")
            /\ UNCHANGED <<state, paid, handled, sends, ships, cancelled>>

\* cancel(order): store.swap(order, NEW, CANCELLED)
Cancel == /\ state = "NEW" /\ state' = "CANCELLED" /\ cancelled' = TRUE
          /\ ships' = IF MessageOnly THEN ships ELSE Inc(ships, 2)
          /\ UNCHANGED <<pc, paid, handled, sends, crashes>>

Step(w) == Swap(w) \/ Read(w) \/ Ship(w) \/ Write(w)
Next == Cancel \/ \E w \in Workers : Deliver(w) \/ Step(w) \/ Crash(w)

Spec == Init /\ [][Next]_vars /\ \A w \in Workers : WF_vars(Deliver(w)) /\ WF_vars(Step(w))

R1 == ships <= 1

R2 == paid ~> (ships > 0 \/ cancelled)

R3 == ships > 0 => paid

R4 == cancelled => ships = 0

=============================================================================
