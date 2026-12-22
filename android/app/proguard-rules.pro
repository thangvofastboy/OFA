# ML Kit (the pairing QR scanner) builds its component registrars by
# reflection from the manifest; without their no-argument constructors the
# release build cannot start the scanner and the app closes.
-keepclassmembers class com.google.mlkit.**.*Registrar { <init>(); }
-keepclassmembers class com.google.android.gms.**.*Registrar { <init>(); }

# WorkManager (pulled in by the Glance home screen widget) opens its Room
# database by reflection on the generated `_Impl` class; without its
# constructor the release build crashes at startup before any screen shows.
-keep class * extends androidx.room.RoomDatabase { <init>(); }

# The embedded Tailscale node (gomobile): Go calls into these classes over JNI
# by name, and a stripped or renamed one aborts the process from native code.
-keep class go.** { *; }
-keep class io.github.thangvofastboy.ofa.gomobile.** { *; }
