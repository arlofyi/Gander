plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
    alias(libs.plugins.roborazzi)
}

// The protocol source of truth (WP-10), two levels above client/android.
val openApiSpec: File = rootProject.file("../../protocol/openapi.yaml")

// The shared SAS vectors (WP-13), read by the SAS unit test so drift between the Rust host and the
// Kotlin client fails the build.
val sasVectors: File = rootProject.file("../../protocol/test-vectors/sas.json")

// The shared deep-zoom tile pyramid vectors (WP-67), read by TilePyramidTest so the Kotlin geometry
// cannot drift from the Rust host's (host/gander-core/src/tiles.rs runs the same file).
val tileVectors: File = rootProject.file("../../protocol/test-vectors/tiles.json")

// One version for the host and the app (self-update spec): `gander.version` in gradle.properties.
// versionCode = major*10000 + minor*100 + patch, so 0.2.0 is 200.
val ganderVersion: String = providers.gradleProperty("gander.version").get()
val ganderVersionCode: Int = run {
    val parts = ganderVersion.split('.')
    require(parts.size == 3 && parts.all { it.toIntOrNull() in 0..99 }) {
        "gander.version must be MAJOR.MINOR.PATCH with each part 0..99, got '$ganderVersion'"
    }
    parts[0].toInt() * 10000 + parts[1].toInt() * 100 + parts[2].toInt()
}

// The release manifest's public key (self-update spec), compiled in from the one tracked file. The
// SPKI DER as base64; several keys (rotation) would be comma separated.
val updateKeyPem: File = rootProject.file("../../release/update-key.pub.pem")
val updateKeysBase64: String = updateKeyPem.readText()
    .lineSequence()
    .map { it.trim() }
    .filter { it.isNotEmpty() && !it.startsWith("-----") }
    .joinToString("")

// Release signing (self-update spec): only when all four variables are set; otherwise
// `assembleRelease` stays unsigned, as before.
val releaseKeystore: String? = providers.environmentVariable("GANDER_KEYSTORE").orNull
val releaseKeystorePassword: String? = providers.environmentVariable("GANDER_KEYSTORE_PASSWORD").orNull
val releaseKeyAlias: String? = providers.environmentVariable("GANDER_KEY_ALIAS").orNull
val releaseKeyPassword: String? = providers.environmentVariable("GANDER_KEY_PASSWORD").orNull
val hasReleaseSigning: Boolean = listOf(releaseKeystore, releaseKeystorePassword, releaseKeyAlias, releaseKeyPassword)
    .all { !it.isNullOrBlank() }
// The search type groups (spec 2026-12-10), published by the host's gander-core::filetypes. Read by
// FileTypeVectorsTest, which skips while the file does not exist.
val fileTypeVectors: File = rootProject.file("../../protocol/test-vectors/filetypes.json")

android {
    namespace = "fyi.arlo.gander"
    compileSdk = libs.versions.compileSdk.get().toInt()

    // NDK r28+ (16 KB page-size aware). The app has no native code of its own; the NDK strips and
    // links the libraries that dependencies (org.jitsi:webrtc) bring. Install it with
    // `sdkmanager "ndk;<version from libs.versions.toml>"`.
    ndkVersion = libs.versions.ndk.get()

    defaultConfig {
        applicationId = "fyi.arlo.gander"
        minSdk = libs.versions.minSdk.get().toInt()
        targetSdk = libs.versions.targetSdk.get().toInt()
        versionCode = ganderVersionCode
        versionName = ganderVersion
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        buildConfigField("String", "UPDATE_KEYS", "\"$updateKeysBase64\"")
        // Only a release build ever installs an update; a debug build shows it and stops there.
        buildConfigField("boolean", "SELF_INSTALL", "false")
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = file(releaseKeystore!!)
                storePassword = releaseKeystorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
            }
        }
    }

    buildTypes {
        release {
            if (hasReleaseSigning) signingConfig = signingConfigs.getByName("release")
            buildConfigField("boolean", "SELF_INSTALL", "true")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        // Store native libraries uncompressed and page-aligned (16 KB with AGP 8.5.1+). Required
        // for the Android 15+ 16 KB page-size support that `cargo xtask check-elf-alignment` checks.
        jniLibs.useLegacyPackaging = false
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }

    lint {
        baseline = file("lint-baseline.xml")
        abortOnError = true
        // Versions are pinned on purpose (gradle/libs.versions.toml); "newer version available"
        // must not turn CI red the day a library publishes.
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
        // targetSdk stays at 36 until the Android 17 (API 37) bump scheduled for spec Phase 3.
        disable += "OldTargetApi"
    }

    sourceSets {
        // Fakes shared by the JVM unit tests and the instrumented tests (scripted host, fake
        // repositories, entry builders). They depend on app classes only, no test library.
        getByName("test").kotlin.directories.add("src/sharedTest/java")
        getByName("androidTest").kotlin.directories.add("src/sharedTest/java")
    }

    testOptions {
        // Robolectric reads the merged resources, so the screenshot tests can render the real strings,
        // fonts and themes. Plain `testDebugUnitTest` neither records nor compares screenshots.
        unitTests.isIncludeAndroidResources = true
        unitTests.all { test ->
            // DTO tests decode every example in the hand-written protocol document straight from
            // the repository, so a change to protocol/openapi.yaml that the Kotlin DTOs do not
            // follow fails `testDebugUnitTest`. Declared as an input so the test re-runs on change.
            test.systemProperty("gander.openapi", openApiSpec.absolutePath)
            test.inputs.file(openApiSpec).withPathSensitivity(PathSensitivity.NONE)
            test.systemProperty("gander.sasVectors", sasVectors.absolutePath)
            test.inputs.file(sasVectors).withPathSensitivity(PathSensitivity.NONE)
            test.systemProperty("gander.tileVectors", tileVectors.absolutePath)
            test.inputs.file(tileVectors).withPathSensitivity(PathSensitivity.NONE)
            test.systemProperty("gander.updateKeyPem", updateKeyPem.absolutePath)
            test.inputs.file(updateKeyPem).withPathSensitivity(PathSensitivity.NONE)
            test.systemProperty("gander.fileTypeVectors", fileTypeVectors.absolutePath)
            test.inputs.files(fileTypeVectors.parentFile.listFiles { f -> f.name == fileTypeVectors.name }.orEmpty())
                .withPathSensitivity(PathSensitivity.NONE)
        }
    }
}

// Compose screenshots (Roborazzi + Robolectric): `./gradlew :app:recordRoborazziDebug` writes the
// PNGs, `:app:verifyRoborazziDebug` fails when one changed. The reference images are committed.
roborazzi {
    outputDir.set(file("src/test/screenshots"))
}

// Room schema export (used by migration tests once the database exists, WP-23).
ksp {
    arg("room.schemaLocation", "$projectDir/schemas")
}

dependencies {
    // AndroidX and Compose
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.core.splashscreen) // launch theme: the Lens on `bg`
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material3.windowsizeclass) // phone versus tablet layouts
    implementation(libs.androidx.compose.material.icons.extended) // file-type glyphs; R8 drops the unused ones

    // Persistence: Room (listing snapshots, cached files, fetch jobs), DataStore (settings, tokens)
    implementation(libs.androidx.room.runtime)
    ksp(libs.androidx.room.compiler)
    implementation(libs.androidx.datastore.preferences)

    // Self-update: the daily background check (WorkManager, 24 h, network connected)
    implementation(libs.androidx.work.runtime)

    // App lock: BiometricPrompt with device-credential fallback (needs a FragmentActivity)
    implementation(libs.androidx.biometric)

    // Networking and images
    implementation(libs.okhttp)
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)

    // Media preview
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.ui)
    implementation(libs.androidx.media3.datasource.okhttp)

    // Pairing scan: CameraX preview + ZXing decode
    implementation(libs.androidx.camera.core)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    implementation(libs.zxing.core)

    // Stream mode (native libraries, 16 KB check applies)
    implementation(libs.webrtc)

    // Kotlin
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)

    // Unit tests (src/test, JVM)
    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.okhttp.mockwebserver)
    testImplementation(libs.okhttp.tls) // HeldCertificate: test certificates generated per run
    testImplementation(libs.snakeyaml) // reads protocol/openapi.yaml examples in DTO tests
    // Screenshot tests (src/test/.../screenshots), JVM only: Compose rendered by Robolectric.
    testImplementation(libs.robolectric)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.androidx.compose.ui.test.junit4)
    testImplementation(libs.androidx.test.ext.junit)

    // Instrumented tests (src/androidTest, emulator or device)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.espresso.core)
    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)

    debugImplementation(libs.androidx.compose.ui.tooling)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
}
