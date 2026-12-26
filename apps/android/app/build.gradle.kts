plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "dev.cairn.android"
    compileSdk = 35
    defaultConfig {
        applicationId = "dev.cairn.android"
        minSdk = 26
        // 28 on purpose: from 29 Android forbids running programs (Java) unpacked by the app.
        targetSdk = 28
        versionCode = 1
        versionName = "0.1.0-beta"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    // One APK per processor, each with its own Java.
    flavorDimensions += "cpu"
    productFlavors {
        create("arm64") { ndk { abiFilters += "arm64-v8a" } }
        create("arm32") { ndk { abiFilters += "armeabi-v7a" } }
        create("x64") { ndk { abiFilters += "x86_64" } }
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    lint { checkReleaseBuilds = false; abortOnError = false }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2024.12.01"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
}
