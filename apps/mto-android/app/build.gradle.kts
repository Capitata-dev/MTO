plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "dev.capitata.mto"
    compileSdk = 35
    defaultConfig {
        applicationId = "dev.capitata.mto"
        // MediaStore.createDeleteRequest needs Android 11.
        minSdk = 30
        targetSdk = 35
        versionCode = 7
        versionName = "0.7"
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
}
