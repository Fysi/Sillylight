import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.android.lint)
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
        allWarningsAsErrors.set(true)
    }
}

dependencies {
    api(libs.serialization.json)
    api(libs.datetime)
    api(libs.coroutines.core)
    api(libs.okhttp)

    testImplementation(libs.junit)
    testImplementation(libs.coroutines.test)
    testImplementation(libs.okhttp.mockwebserver)
}

lint {
    warningsAsErrors = true
    // Versions are bumped on purpose, not because lint noticed a new one.
    disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
}

tasks.test {
    val fixtures = rootProject.layout.projectDirectory.dir("fixtures")
    val contract = rootProject.layout.projectDirectory.file("../api/openapi.json")
    inputs.dir(fixtures).withPathSensitivity(PathSensitivity.RELATIVE)
    inputs.file(contract).withPathSensitivity(PathSensitivity.NONE)
    systemProperty("fixtures", fixtures.asFile.path)
    systemProperty("contract", contract.asFile.path)
}
