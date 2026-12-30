package shop;

import java.util.concurrent.ConcurrentHashMap;

/** Stands for the database: single reads and writes are atomic, and nothing spans two of them. */
public class Store {
    public enum State { NEW, PAID, SHIPPED, CANCELLED }

    private final ConcurrentHashMap<String, State> states = new ConcurrentHashMap<>();

    public State read(String order) { return states.getOrDefault(order, State.NEW); }

    public void write(String order, State state) { states.put(order, state); }

    /** Writes the new state only when the order is still in the old one. */
    public boolean swap(String order, State from, State to) {
        if (from == State.NEW) states.putIfAbsent(order, State.NEW);
        return states.replace(order, from, to);
    }
}
