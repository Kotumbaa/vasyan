# Vasyan Android ProGuard / R8 rules
-keep class app.vasyan.android.core.model.** { *; }
-keep class app.vasyan.android.core.crypto.** { *; }
-keep class app.vasyan.android.core.lyrics.** { *; }
-keep class app.vasyan.android.core.network.** { *; }

# Keep Chicory WASM runtime classes
-dontwarn com.dylibso.chicory.**
-keep class com.dylibso.chicory.** { *; }
