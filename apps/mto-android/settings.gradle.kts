pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}
rootProject.name = "mto-android"
include(":app")

// The aoa-link phone library, from the submodule.
include(":aoalink")
project(":aoalink").projectDir = file("../../third_party/aoa-link/android/lib")
