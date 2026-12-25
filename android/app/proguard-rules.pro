# PinShot Android ProGuard / R8 Rules (Google Play Release)
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod

# Keep Media3 & Jellyfin FFmpeg audio/video decoders discovered via reflection
-keep class androidx.media3.decoder.ffmpeg.** { *; }
-keep class androidx.media3.exoplayer.** { *; }
-keep class androidx.media3.session.** { *; }

# Keep Google Play Billing Library
-keep class com.android.vending.billing.** { *; }
-keep class com.android.billingclient.api.** { *; }

# Keep jcifs-ng SMB2/SMB3 & BouncyCastle NTLMv2 crypto providers discovered via reflection
-keep class jcifs.** { *; }
-keep class org.bouncycastle.jcajce.** { *; }
-keep class org.bouncycastle.jce.provider.** { *; }
-keep class org.bouncycastle.crypto.digests.** { *; }
-dontwarn jcifs.**
-dontwarn org.bouncycastle.**
-dontwarn org.slf4j.**
-dontwarn javax.naming.**
-dontwarn javax.xml.**
-dontwarn java.lang.management.**

# Keep ML Kit on-device Chinese OCR & ZXing offline QR/barcode decoders
-keep class com.google.mlkit.** { *; }
-keep class com.google.mlkit.vision.text.chinese.** { *; }
-keep class com.google.zxing.** { *; }
-dontwarn com.google.mlkit.**
-dontwarn com.google.android.gms.**

# Keep CameraX 1.4.x Camera2 provider, lifecycle bindings & PreviewView classes for R8 release AAB/APK
-keep class androidx.camera.camera2.Camera2Config$DefaultProvider { *; }
-keep class * implements androidx.camera.core.CameraXConfig$Provider { *; }
-keep class androidx.camera.camera2.** { *; }
-keep class androidx.camera.core.** { *; }
-keep class androidx.camera.lifecycle.** { *; }
-keep class androidx.camera.view.** { *; }
-dontwarn androidx.camera.**
