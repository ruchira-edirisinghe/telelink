import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The release key stays outside git. Without android/keystore.properties a release build is unsigned.
val key = Properties().apply { rootProject.file("keystore.properties").takeIf { it.exists() }?.inputStream()?.use(::load) }

android {
    namespace = "app.telelink"
    compileSdk = 36

    defaultConfig {
        applicationId = "app.telelink"
        minSdk = 26
        targetSdk = 36
        versionCode = 8
        versionName = "0.2.1"
        // Google Play brings its own updates and does not allow an app to install others.
        val forPlay = gradle.startParameter.taskNames.any { it.contains("bundle", ignoreCase = true) }
        manifestPlaceholders["newVersions"] = "android.permission." + if (forPlay) "INTERNET" else "REQUEST_INSTALL_PACKAGES"
    }
    // The same app twice: `high` with everything on, and `low` for small and older phones, 32-bit ones too.
    flavorDimensions += "power"
    productFlavors {
        create("high") {
            dimension = "power"
            buildConfigField("boolean", "CALM", "false")
            ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        }
        create("low") {
            dimension = "power"
            buildConfigField("boolean", "CALM", "true")
            ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
        }
    }
    signingConfigs {
        if (key.isNotEmpty()) create("release") {
            storeFile = file(key.getProperty("storeFile"))
            storePassword = key.getProperty("storePassword")
            keyAlias = key.getProperty("keyAlias")
            keyPassword = key.getProperty("keyPassword")
        }
    }
    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release")
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

dependencies {
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("androidx.activity:activity-compose:1.12.4")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    implementation("androidx.compose.foundation:foundation:1.10.3")
    implementation("androidx.camera:camera-camera2:1.5.0")
    implementation("androidx.camera:camera-lifecycle:1.5.0")
    implementation("androidx.camera:camera-view:1.5.0")
    implementation("io.github.kyant0:backdrop:2.0.2")
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    implementation("com.airbnb.android:lottie-compose:6.7.1")
    implementation("androidx.exifinterface:exifinterface:1.4.1")
    implementation("com.caverock:androidsvg-aar:1.4")
    implementation("io.github.pytgcalls:ntgcalls:4.0.0-rc04")
}

// ntgcalls declares API 37 although it brings no resources and only wraps a native library.
tasks.matching { it.name.startsWith("check") && it.name.endsWith("AarMetadata") }.configureEach { enabled = false }
