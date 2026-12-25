# The code is public, so its names stay as they are and reports of problems can be read.
-dontobfuscate
-keepattributes SourceFile,LineNumberTable,*Annotation*,Signature,InnerClasses,EnclosingMethod

# The Rust core is called through JNA, which finds everything by its name.
-keep class com.sun.jna.** { *; }
-keep class * extends com.sun.jna.** { *; }
-keep interface * extends com.sun.jna.** { *; }
-keep class uniffi.** { *; }
-dontwarn java.awt.**

# The call library asks for its classes from native code.
-keep class org.pytgcalls.** { *; }
-keep class io.github.pytgcalls.** { *; }
-keep class org.webrtc.** { *; }
-keep class org.jni_zero.** { *; }
-dontwarn org.webrtc.**
-dontwarn org.jni_zero.**
-dontwarn javax.annotation.**
