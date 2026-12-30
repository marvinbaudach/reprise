pluginManagement {
    repositories {
        google()
        // Google's mirror of Maven Central. Central answers HTTP 429 to shared
        // CI runners, and Gradle stops at a 429 instead of asking the next
        // repository (#1451). The mirror answers 404 for what it lacks, so
        // Central still serves the rest. F-Droid's scanner allows this URL.
        maven("https://maven-central.storage-download.googleapis.com/maven2")
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        // The mirror comes first for the same reason as above (#1451).
        maven("https://maven-central.storage-download.googleapis.com/maven2")
        mavenCentral()
    }
}

rootProject.name = "reprise-spike"
include(":app")
include(":lint-contract")
