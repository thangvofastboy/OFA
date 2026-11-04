# ML Kit (the pairing QR scanner) builds its component registrars by
# reflection from the manifest; without their no-argument constructors the
# release build cannot start the scanner and the app closes.
-keepclassmembers class com.google.mlkit.**.*Registrar { <init>(); }
-keepclassmembers class com.google.android.gms.**.*Registrar { <init>(); }
