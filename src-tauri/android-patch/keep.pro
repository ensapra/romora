# R8 rules for the APK patcher's libraries, added to every Android build by scripts/android-patching.mjs.
# ARSCLib carries its own copies of a few of Android's classes (android.util.AttributeSet...).
# Renaming those also renames them in the methods Android calls on the app, which then crashes on
# start. apksig reads its own fields by reflection to sign.
-keep class android.** { *; }
-keep class org.xmlpull.** { *; }
-keep class com.android.apksig.** { *; }
# The older APK signature format (apps for Android 6 and before, such as PPSSPP) is read through
# annotations on those fields.
-keepattributes RuntimeVisible*Annotations,AnnotationDefault,Signature,InnerClasses,EnclosingMethod
