plugins {
    id("com.android.application")
}

android {
    namespace = "dev.capitata.mto"
    compileSdk = 35
    defaultConfig {
        applicationId = "dev.capitata.mto"
        targetSdk = 35
        versionCode = 11
        versionName = "0.11"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    // standard: MTO Link (Android 11 and later). retro: MTO Link Retro, the same app for
    // Android 5.0 to 10; up to Android 10 it writes Music/ as plain files (LegacyMusicStore).
    // Both answer the same accessory, so the PC does not tell them apart.
    flavorDimensions += "os"
    productFlavors {
        create("standard") {
            dimension = "os"
            // MediaStore.createDeleteRequest needs Android 11.
            minSdk = 30
        }
        create("retro") {
            dimension = "os"
            minSdk = 21
            applicationIdSuffix = ".retro"
        }
    }
    // Release builds are signed only when MTO_KEYSTORE names a keystore (the release workflow
    // writes it from a secret). Without it, assembleRelease makes unsigned APKs.
    val keystore = System.getenv("MTO_KEYSTORE")?.takeIf { it.isNotEmpty() }
    if (keystore != null) {
        signingConfigs {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("MTO_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("MTO_KEY_ALIAS")
                keyPassword = System.getenv("MTO_KEY_PASSWORD")
            }
        }
        buildTypes {
            getByName("release") {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    jvmToolchain(17)
}

dependencies {
    implementation(project(":aoalink"))
    testImplementation("junit:junit:4.13.2")
    // On a phone or emulator: .\gradlew.bat :app:connectedRetroDebugAndroidTest (LegacyMusicStore, Android 10 and earlier).
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("junit:junit:4.13.2")
}
