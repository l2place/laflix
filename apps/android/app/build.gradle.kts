plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "app.laflix.tv"
    compileSdk = 35

    defaultConfig {
        applicationId = "app.laflix.tv"
        minSdk = 24
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
    }

    buildTypes {
        getByName("debug") {
            isMinifyEnabled = false
        }
        getByName("release") {
            isMinifyEnabled = false
            // No signingConfig is configured: release builds are unsigned until a
            // keystore is supplied. See docs/ANDROID_TV.md.
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    // WindowCompat / WindowInsetsControllerCompat for immersive full-screen.
    implementation("androidx.core:core-ktx:1.13.1")
    // WebViewAssetLoader: serves assets/www from an https origin with relative paths.
    implementation("androidx.webkit:webkit:1.11.0")
}
