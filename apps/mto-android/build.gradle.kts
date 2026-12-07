plugins {
    id("com.android.library") version "9.5.3" apply false
    id("com.android.application") version "9.5.3" apply false
    id("org.jetbrains.kotlin.android") version "2.4.21" apply false // same as third_party/aoa-link (CodeQL there needs Kotlin below 2.4.30)
}
