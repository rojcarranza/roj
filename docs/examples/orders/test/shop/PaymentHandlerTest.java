package shop;

import java.util.ArrayList;
import java.util.List;

public class PaymentHandlerTest {
    public static void main(String[] args) {
        List<String> shipped = new ArrayList<>();
        PaymentHandler handler = new PaymentHandler(new Store(), shipped::add);
        handler.paid("a");
        handler.paid("a");
        check(shipped.equals(List.of("a")), "a repeated message ships once");
        check(handler.cancel("b"), "a new order can be cancelled");
        handler.paid("b");
        check(shipped.equals(List.of("a")), "a cancelled order stays");
        check(!handler.cancel("a"), "a shipped order cannot be cancelled");
        System.out.println("4 passed");
    }

    static void check(boolean ok, String what) { if (!ok) throw new AssertionError(what); }
}
