package shop;

import shop.Store.State;

/** Several workers call this at once, each with one message of the payment provider. */
public class PaymentHandler {
    private final Store store;
    private final Warehouse warehouse;

    public PaymentHandler(Store store, Warehouse warehouse) {
        this.store = store;
        this.warehouse = warehouse;
    }

    public void paid(String order) {
        if (!store.swap(order, State.NEW, State.PAID) && store.read(order) != State.PAID) return;
        // A worker that stopped after PAID is finished by the provider's next message.
        warehouse.ship(order);
        store.write(order, State.SHIPPED);
    }

    public boolean cancel(String order) {
        return store.swap(order, State.NEW, State.CANCELLED);
    }
}
