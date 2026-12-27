package dev.cairn.admin;

/** A refusal the client can understand: `code` is for programs, the message for people. */
final class Fail extends RuntimeException {
    enum Code {
        BAD_REQUEST,
        TOO_LARGE,
        TOO_MANY,
        DUPLICATE,
        FORBIDDEN,
        UNKNOWN_OPERATION,
        NOT_FOUND,
        NOT_SUPPORTED,
        CONFLICT,
        TIMEOUT,
        CANCELLED,
        /** Something was done before it stopped; the message says how much. */
        PARTIAL,
        INTERNAL
    }

    final Code code;

    Fail(Code code, String message) {
        super(message, null, false, false);
        this.code = code;
    }
}
