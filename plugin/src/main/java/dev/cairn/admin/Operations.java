package dev.cairn.admin;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.function.BiConsumer;
import java.util.function.BooleanSupplier;

/** Everything a client can ask for, each with the permission it takes. */
final class Operations {
    /** One request while it runs. */
    record Call(JsonObject args, BooleanSupplier cancelled, BiConsumer<Long, Long> progress, long deadline) {
        void check() {
            if (cancelled.getAsBoolean()) {
                throw new Fail(Fail.Code.CANCELLED, "annullato");
            }
        }

        String text(String name) {
            JsonElement value = args.get(name);
            if (value == null || !value.isJsonPrimitive()) {
                throw new Fail(Fail.Code.BAD_REQUEST, "manca " + name);
            }
            return value.getAsString();
        }

        int whole(String name, int min, int max) {
            JsonElement value = args.get(name);
            try {
                int number = value.getAsBigDecimal().intValueExact();
                if (number >= min && number <= max) {
                    return number;
                }
            } catch (RuntimeException e) {
                // Reported below, like a number out of range.
            }
            throw new Fail(Fail.Code.BAD_REQUEST, name + " deve essere un numero intero fra " + min + " e " + max);
        }

        double number(String name, double min, double max) {
            JsonElement value = args.get(name);
            try {
                double number = value.getAsDouble();
                if (number >= min && number <= max) {
                    return number;
                }
            } catch (RuntimeException e) {
                // Reported below, like a number out of range.
            }
            throw new Fail(Fail.Code.BAD_REQUEST, name + " deve essere un numero fra " + min + " e " + max);
        }

        boolean flag(String name) {
            JsonElement value = args.get(name);
            return value != null && value.isJsonPrimitive() && value.getAsBoolean();
        }
    }

    interface Action {
        JsonElement run(Call call) throws Exception;
    }

    record Operation(Permission permission, boolean slow, Action action) {}

    private final Map<String, Operation> all = new LinkedHashMap<>();

    void add(String name, Permission permission, Action action) {
        all.put(name, new Operation(permission, false, action));
    }

    /** Work that reports progress and is not bound by the usual timeout. */
    void addSlow(String name, Permission permission, Action action) {
        all.put(name, new Operation(permission, true, action));
    }

    Operation find(String name) {
        Operation found = all.get(name);
        if (found == null) {
            throw new Fail(Fail.Code.UNKNOWN_OPERATION, "operazione sconosciuta: " + name);
        }
        return found;
    }

    /** Names a client with these permissions can use: the negotiated capabilities. */
    java.util.List<String> allowed(java.util.Set<Permission> permissions) {
        return all.entrySet().stream()
                .filter(e -> permissions.contains(e.getValue().permission()))
                .map(Map.Entry::getKey)
                .toList();
    }
}
