# PinShot Android ProGuard / R8 Rules (Google Play Release)
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod

# Keep Media3 & Jellyfin FFmpeg audio/video decoders discovered via reflection
-keep class androidx.media3.decoder.ffmpeg.** { *; }
-keep class androidx.media3.exoplayer.** { *; }
-keep class androidx.media3.session.** { *; }

# Keep Google Play Billing Library
-keep class com.android.vending.billing.** { *; }
-keep class com.android.billingclient.api.** { *; }

# Keep jcifs-ng SMB2/SMB3 reflection providers
-keep class jcifs.** { *; }
-dontwarn jcifs.**
-dontwarn org.bouncycastle.**
-dontwarn org.slf4j.**
-dontwarn javax.naming.**
-dontwarn javax.xml.**
-dontwarn java.lang.management.**
