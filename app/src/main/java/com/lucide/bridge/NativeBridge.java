package com.lucide.bridge;

/**
 * Thin JNI bridge between Android/Java and the Rust core ({@code lucide_core}).
 */
public final class NativeBridge {
    static {
        System.loadLibrary("lucide_core");
    }

    private NativeBridge() {
        // Utility class; not instantiable.
    }

    /**
     * Calls the Rust-side ping / health check.
     *
     * @return health string from {@code lucide_core}
     */
    public static native String nativePing();
}
