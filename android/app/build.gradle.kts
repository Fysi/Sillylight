import com.android.build.api.artifact.SingleArtifact
import java.time.Duration
import org.gradle.api.tasks.PathSensitivity.NONE
import org.gradle.api.tasks.PathSensitivity.RELATIVE

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    // No org.jetbrains.kotlin.android: AGP 9 has Kotlin built in.
}

/**
 * Which server the app talks to. For development, use one of these with any Gradle command, or put the property in
 * ~/.gradle/gradle.properties:
 *
 *     -PsillylightApi=http://10.0.2.2:8787    a Worker on this computer, seen from the emulator (debug builds only)
 *     -PsillylightApi=fixtures                no server: the invented replies in android/fixtures (debug builds only)
 */
val apiUrl = providers.gradleProperty("sillylightApi")
    .getOrElse("https://sillylight-weather-staging.invalid") // Until staging exists. `.invalid` never belongs to anyone.

android {
    namespace = "app.sillylight"
    compileSdk { version = release(37) { minorApiLevel = 1 } }

    defaultConfig {
        applicationId = "app.sillylight" // Permanent once on Play. The owner still has to confirm it.
        minSdk = 31
        targetSdk = 37
        versionCode = providers.gradleProperty("versionCode").getOrElse("1").toInt()
        versionName = "0.1.0"
        buildConfigField("String", "API_URL", "\"$apiUrl\"")
    }

    androidResources { localeFilters += "en" }

    buildTypes {
        debug { applicationIdSuffix = ".debug" }
        release {
            optimization { enable = true } // R8 code and resource shrinking. Exceptions are in src/main/keepRules.
            // Each machine's own debug key, so that a release build can be tried on a phone. Play needs the upload key.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    // The same files the tests use. They never go into a release.
    sourceSets.named("debug") { assets.directories.add("../fixtures") }

    testOptions {
        unitTests {
            isIncludeAndroidResources = true
            all {
                it.maxHeapSize = "2g"
                it.testLogging.quiet.events("failed") // Or the log of `./verify` says how many, but not which.
                it.timeout = Duration.ofMinutes(20) // A test that waits for ever would otherwise hang the build.
                it.systemProperty("roborazzi.test.record", "true")
                it.systemProperty("robolectric.pixelCopyRenderMode", "hardware")
            }
        }
    }

    lint {
        warningsAsErrors = true
        abortOnError = true
        checkDependencies = true
        // Versions are bumped on purpose, not because lint noticed a new one.
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
    }
}

kotlin {
    compilerOptions { allWarningsAsErrors.set(true) }
}

dependencies {
    implementation(project(":core"))
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.animation)
    implementation(libs.compose.material3)

    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.viewmodel.navigation3)
    implementation(libs.androidx.navigation3.runtime)
    implementation(libs.androidx.navigation3.ui)
    implementation(libs.androidx.glance.appwidget)
    implementation(libs.androidx.glance.material3)
    implementation(libs.androidx.locationbutton.compose)
    implementation(libs.androidx.work.runtime)
    implementation(libs.coroutines.android)
    implementation(libs.color.utilities)

    debugImplementation(libs.compose.ui.test.manifest)

    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.compose.ui.test.junit4)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.androidx.work.testing)
    testImplementation(libs.okhttp.mockwebserver)
    testImplementation(libs.coroutines.test)
}

/**
 * Android hands a saved screen back after an update, by class name. If R8 had renamed the class, the new version would
 * not find it and the app would crash until its data was cleared.
 */
androidComponents.onVariants(androidComponents.selector().withBuildType("release")) { variant ->
    val mapping = variant.artifacts.get(SingleArtifact.OBFUSCATION_MAPPING_FILE)
    val sources = layout.projectDirectory.dir("src/main/kotlin")
    val done = layout.buildDirectory.file("checked/navigation-names")
    val checkNavigationNames = tasks.register("checkNavigationNames") {
        inputs.file(mapping).withPathSensitivity(NONE)
        inputs.dir(sources).withPathSensitivity(RELATIVE)
        outputs.file(done)
        doLast {
            val declaration = Regex("""(?:object|class) (\w+)(?:\(.*\))? : NavKey""")
            val expected = sources.asFileTree.flatMap { file -> declaration.findAll(file.readText()).map { it.groupValues[1] } }
            check(expected.size >= 4) { "found only $expected, so this check no longer understands how keys are declared" }
            val names = mapping.get().asFile.readLines().filter { !it.startsWith(" ") && " -> " in it }
                .associate { it.substringBefore(" -> ") to it.substringAfter(" -> ").removeSuffix(":") }
            for (key in expected) {
                val (before, after) = checkNotNull(names.entries.find { it.key.endsWith(".$key") }) { "$key is not in the release" }
                check(before == after) { "R8 renamed $before to $after. See src/main/keepRules/navigation.keep." }
            }
            done.get().asFile.writeText(expected.joinToString("\n"))
        }
    }
    tasks.named("check") { dependsOn(checkNavigationNames) }
}
