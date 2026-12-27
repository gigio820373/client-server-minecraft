package dev.cairn.admin;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParseException;
import com.google.gson.JsonParser;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.HexFormat;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/** Frames of four length bytes and UTF-8 JSON, and the proofs of the handshake. */
final class Wire {
    static final int MAX_REQUEST = 1024 * 1024;
    static final int MAX_ANSWER = 4 * 1024 * 1024;
    private static final SecureRandom RANDOM = new SecureRandom();

    private Wire() {}

    /** The next object, or null when the other side closed between two frames. */
    static JsonObject read(DataInputStream in, int limit) throws IOException {
        int first = in.read();
        if (first < 0) {
            return null;
        }
        byte[] rest = in.readNBytes(3);
        if (rest.length < 3) {
            throw new EOFException();
        }
        int length = first << 24 | (rest[0] & 255) << 16 | (rest[1] & 255) << 8 | rest[2] & 255;
        if (length < 0 || length > limit) {
            // What follows cannot be trusted: the connection ends here.
            throw new Fail(Fail.Code.TOO_LARGE, "il messaggio supera " + limit + " byte");
        }
        byte[] bytes = in.readNBytes(length);
        if (bytes.length < length) {
            throw new EOFException();
        }
        try {
            JsonElement value = JsonParser.parseString(new String(bytes, StandardCharsets.UTF_8));
            if (value.isJsonObject()) {
                return value.getAsJsonObject();
            }
        } catch (JsonParseException | StackOverflowError e) {
            // Reported below: a deep nest of brackets is as wrong as a missing one.
        }
        throw new Fail(Fail.Code.BAD_REQUEST, "il messaggio non è un oggetto JSON");
    }

    static void write(OutputStream out, JsonObject value) throws IOException {
        byte[] bytes = value.toString().getBytes(StandardCharsets.UTF_8);
        if (bytes.length > MAX_ANSWER) {
            throw new Fail(Fail.Code.TOO_LARGE, "la risposta è troppo grande: chiedi una zona più piccola");
        }
        out.write(ByteBuffer.allocate(4 + bytes.length).putInt(bytes.length).put(bytes).array());
        out.flush();
    }

    static String nonce() {
        byte[] bytes = new byte[16];
        RANDOM.nextBytes(bytes);
        return HexFormat.of().formatHex(bytes);
    }

    static String proof(String key, String side, String first, String second) {
        try {
            Mac mac = Mac.getInstance("HmacSHA256");
            mac.init(new SecretKeySpec(key.getBytes(StandardCharsets.UTF_8), "HmacSHA256"));
            byte[] text = ("cairn-admin:" + side + ":" + first + ":" + second).getBytes(StandardCharsets.UTF_8);
            return HexFormat.of().formatHex(mac.doFinal(text));
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    /** Takes the same time whatever differs. */
    static boolean same(String a, String b) {
        return MessageDigest.isEqual(a.getBytes(StandardCharsets.UTF_8), b.getBytes(StandardCharsets.UTF_8));
    }
}
