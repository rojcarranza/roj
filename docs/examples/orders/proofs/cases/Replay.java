import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import shop.*;

/** Forces orders of events on the shipped classes. The warehouse and the store are the hooks. */
public class Replay {
    static class Stop extends Error {}
    static boolean failed;

    /** Counts shipments; can hold the first one open, or stop the worker around it. */
    static class Hook implements Warehouse {
        final AtomicInteger ships = new AtomicInteger();
        volatile Runnable during = () -> {};
        public void ship(String order) {
            ships.incrementAndGet();
            Runnable r = during;
            during = () -> {};
            r.run();
        }
    }

    static void expect(boolean ok, String what) {
        System.out.println((ok ? "  held:   " : "  BROKEN: ") + what);
        if (!ok) failed = true;
    }

    /** A second worker runs while the first is inside ship(). One that waits on the first is let be. */
    static void meanwhile(Runnable work) {
        Thread t = new Thread(work);
        t.start();
        try { t.join(TimeUnit.SECONDS.toMillis(2)); } catch (InterruptedException e) { throw new AssertionError(e); }
    }

    static void stopped(Runnable work) {
        try { work.run(); throw new AssertionError("the worker did not stop"); } catch (Stop e) { }
    }

    public static void main(String[] args) {
        Hook w = new Hook();
        PaymentHandler h = new PaymentHandler(new Store(), w);
        switch (args[0]) {
            case "R1": {
                h.paid("control"); h.paid("control");
                expect(w.ships.get() == 1, "control: one message after the other ships " + w.ships.get());

                Hook race = new Hook();
                PaymentHandler r = new PaymentHandler(new Store(), race);
                race.during = () -> meanwhile(() -> r.paid("a"));
                r.paid("a");
                expect(race.ships.get() <= 1, "same message on a second worker during ship(): shipped " + race.ships.get() + " times");

                Hook crash = new Hook();
                PaymentHandler c = new PaymentHandler(new Store(), crash);
                crash.during = () -> { throw new Stop(); };
                stopped(() -> c.paid("a"));
                c.paid("a");
                expect(crash.ships.get() <= 1, "worker stops after ship(), message comes again: shipped " + crash.ships.get() + " times");
                break;
            }
            case "R2": {
                // stops after PAID is written and before the warehouse has the order
                Store store = new Store() {
                    boolean once = true;
                    @Override public boolean swap(String o, State from, State to) {
                        boolean done = super.swap(o, from, to);
                        if (once && done && to == State.PAID) { once = false; throw new Stop(); }
                        return done;
                    }
                };
                PaymentHandler s = new PaymentHandler(store, w);
                stopped(() -> s.paid("a"));
                s.paid("a");
                expect(w.ships.get() >= 1, "worker stops after PAID, message comes again: shipped " + w.ships.get() + " times");
                break;
            }
            case "R3": {
                h.cancel("a");
                h.cancel("a");
                expect(w.ships.get() == 0, "no payment message, only cancel(): shipped " + w.ships.get() + " times");
                h.paid("b");
                expect(w.ships.get() == 1, "control: a payment message ships " + w.ships.get());
                break;
            }
            case "R4": {
                expect(h.cancel("a"), "a new order can be cancelled");
                h.paid("a"); h.paid("a");
                expect(w.ships.get() == 0, "payment after cancel: shipped " + w.ships.get() + " times");

                Hook mid = new Hook();
                PaymentHandler m = new PaymentHandler(new Store(), mid);
                boolean[] cancelled = {false};
                mid.during = () -> meanwhile(() -> cancelled[0] = m.cancel("b"));
                m.paid("b");
                expect(!cancelled[0], "cancel() during ship() answers " + cancelled[0]);

                Hook late = new Hook();
                PaymentHandler l = new PaymentHandler(new Store(), late);
                late.during = () -> { throw new Stop(); };
                stopped(() -> l.paid("c"));
                expect(!l.cancel("c"), "cancel() after a worker stopped in ship() is refused");
                break;
            }
            default: throw new AssertionError(args[0]);
        }
        System.out.println(failed ? args[0] + " BROKEN on the shipped code (see the lines above)" : args[0] + " held");
        System.exit(failed ? 1 : 0);
    }
}
