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
        versionCode = 5
        versionName = "0.4.1-beta"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    // "device" is the one app for every phone and tablet; "x64" only serves the emulator tests.
    flavorDimensions += "cpu"
    productFlavors {
        create("device") {}
        create("x64") {}
    }
    // The same key from one build to the next, so an update installs over the old one.
    val key = System.getenv("CAIRN_KEYSTORE")
    signingConfigs {
        if (key != null) getByName("debug") {
            storeFile = file(key)
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    androidResources { noCompress += "xz" }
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
    implementation("org.tukaani:xz:1.10")
    testImplementation("junit:junit:4.13.2")
    // Android's own org.json is only a shell outside a device.
    testImplementation("org.json:json:20240303")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
}
