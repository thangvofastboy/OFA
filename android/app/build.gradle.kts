import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// One file holds the version, so a deploy script can raise it (see version.properties).
val appVersion = Properties().apply {
    rootProject.file("version.properties").inputStream().use { load(it) }
}

android {
    namespace = "io.github.thangvofastboy.ofa.remote"
    // Compose 1.13 needs 37.1; targetSdk stays 37.
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }

    // Lists the app in the phone's per-app language settings (Android 13+).
    androidResources {
        generateLocaleConfig = true
    }

    // The in-app language switch needs every language in the install.
    bundle {
        language {
            enableSplit = false
        }
    }

    defaultConfig {
        applicationId = "io.github.thangvofastboy.ofa.remote"
        minSdk = 26
        targetSdk = 37
        versionCode = appVersion.getProperty("versionCode").toInt()
        versionName = appVersion.getProperty("versionName")
    }

    // The release key lives outside the repo; its path and passwords come from
    // ~/.gradle/gradle.properties. Without them, a release build falls back to the debug key.
    val releaseKey = providers.gradleProperty("ofaRemoteStoreFile").orNull?.let { file(it) }?.takeIf { it.exists() }
    signingConfigs {
        if (releaseKey != null) {
            create("release") {
                storeFile = releaseKey
                storePassword = providers.gradleProperty("ofaRemoteStorePassword").get()
                keyAlias = providers.gradleProperty("ofaRemoteKeyAlias").get()
                keyPassword = providers.gradleProperty("ofaRemoteKeyPassword").get()
                storeType = "pkcs12"
            }
        }
    }

    buildTypes {
        // Beside the release build on one phone: a debug key cannot update a release-signed app.
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName(if (releaseKey != null) "release" else "debug")
        }
    }
    // Built-in Kotlin takes its jvmTarget from targetCompatibility.
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
    // The Go node's libgojni.so is ~22 MB; compressed it adds ~8 MB to the APK the app downloads to update itself.
    packaging { jniLibs { useLegacyPackaging = true } }
}

val tailnetAar = file("libs/tailnet.aar")
if (!tailnetAar.exists()) {
    throw GradleException("android/app/libs/tailnet.aar is missing: run `just android-tailnet` from the repository root (needs Go and the NDK)")
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.activity.compose)
    implementation(libs.biometric)
    implementation(libs.fragment)
    // Release builds keep only the icons used (R8).
    implementation(libs.compose.icons.extended)
    implementation(libs.compose.material3)
    implementation(libs.coroutines.android)
    implementation(libs.exifinterface)
    // The home-screen widget; it brings WorkManager and DataStore along.
    implementation(libs.glance.appwidget)
    // Backdrop blur for the floating glass tab bar.
    implementation(libs.haze.blur)
    implementation(libs.lifecycle.compose)
    implementation(libs.lifecycle.process)
    // Scans the pairing QR through Play services, so the app needs no camera permission.
    implementation(libs.scanner)
    // The embedded Tailscale node, built from android/tailnet by `just android-tailnet` (git-ignored).
    implementation(files(tailnetAar))
    // The Browser screen's WebView reaches the computer through that node's proxy.
    implementation(libs.webkit)
    // Saver's periodic check while the monitor service is stopped.
    implementation(libs.work.runtime)
    testImplementation(libs.json)
    testImplementation(libs.junit)
}
