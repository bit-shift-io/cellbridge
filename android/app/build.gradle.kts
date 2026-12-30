import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// The shared test-phone key is committed at android/keystore/ so every PC signs
// identically; `android/keystore.properties` supplies it. Adapted from
// qlaunch/pige (bitshift, MIT).
val keystoreProperties = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}
val hasSharedKey = keystoreProperties.getProperty("storeFile") != null

android {
    buildFeatures { buildConfig = true }
    namespace = "dev.cellbridge.cellbridge"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    // `icedAndroidJava` is supplied by scripts/build.sh from Cargo's resolved
    // pinned dependency; it holds IcedActivity. Unit-test runs need no native build.
    sourceSets.getByName("main").java.setSrcDirs(listOf(
        "src/main/kotlin",
        providers.gradleProperty("icedAndroidJava").getOrElse("src/main/none"),
    ))

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "dev.cellbridge.cellbridge"
        minSdk = 24
        targetSdk = 36
        // Supplied by scripts/build.sh from the workspace Cargo version (YYYY.MM.PATCH),
        // so each build is newer than the last. The fallbacks mark a bare Gradle run.
        versionCode = providers.gradleProperty("cellbridgeVersionCode").getOrElse("1").toInt()
        versionName = providers.gradleProperty("cellbridgeVersionName").getOrElse("0.0.0")
        ndk { abiFilters += "arm64-v8a" }
    }

    signingConfigs {
        if (hasSharedKey) {
            create("shared") {
                storeFile = rootProject.file(keystoreProperties.getProperty("storeFile"))
                storePassword = keystoreProperties.getProperty("storePassword")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("keyPassword")
            }
        }
    }

    // Debug and release both use the shared key, so installs from different
    // machines replace one another. A missing keystore.properties falls back
    // to the local debug key.
    val signing = if (hasSharedKey) signingConfigs.getByName("shared") else signingConfigs.getByName("debug")

    buildTypes {
        debug { signingConfig = signing }
        release { signingConfig = signing }
    }

    testOptions { unitTests.isIncludeAndroidResources = true }
}

dependencies {
    // IcedActivity extends NativeActivity and uses customview for the insets.
    implementation("androidx.customview:customview:1.1.0")
    // EncryptedSharedPreferences, so the WireGuard private key is not readable at
    // rest. There is deliberately no plaintext SharedPreferences fallback.
    implementation("androidx.security:security-crypto:1.1.0")
    // Tink's compile-time annotations are referenced during release shrinking.
    compileOnly("com.google.errorprone:error_prone_annotations:2.36.0")
    compileOnly("com.google.code.findbugs:jsr305:3.0.2")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.17")
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}
