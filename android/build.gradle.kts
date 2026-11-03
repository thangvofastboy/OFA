// AGP 9 compiles Kotlin itself and bundles KGP 2.2.10; this raises it to the
// catalog's Kotlin, which the Compose compiler plugin must match.
buildscript {
    repositories { mavenCentral() }
    dependencies { classpath(libs.kotlin.gradle.plugin) }
}

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
}
