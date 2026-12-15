import java.util.Properties

plugins {
    id("com.android.application") version "8.10.1"
    id("org.jetbrains.kotlin.android") version "2.1.20"
}

// From android/build.sh: Rune's Kotlin host sources and the directory holding lib/<abi>/libloser.so.
val runeKotlin: String = providers.gradleProperty("loser.runeKotlin").get()
val jniDir: String = providers.gradleProperty("loser.jniLibs").get()
val iconRes = layout.buildDirectory.dir("icon-res")

// The release key, outside the repo: LOSER_KEYSTORE_PROPERTIES, else ~/.loser/keystore.properties
// (storeFile, storePassword, keyAlias, keyPassword). Without one, release builds use the debug key.
val keystoreProps = Properties().apply {
    val path = System.getenv("LOSER_KEYSTORE_PROPERTIES") ?: "${System.getProperty("user.home")}/.loser/keystore.properties"
    val f = file(path)
    if (f.isFile) f.inputStream().use { load(it) }
}
val hasReleaseKey = keystoreProps.getProperty("storeFile") != null

android {
    namespace = "app.loser"
    compileSdk = 36
    defaultConfig {
        applicationId = "app.loser"
        minSdk = 26
        targetSdk = 35
        versionCode = 2
        versionName = "0.1.1"
    }
    sourceSets["main"].apply {
        manifest.srcFile("AndroidManifest.xml")
        java.srcDirs("src", runeKotlin)
        res.srcDirs("res", iconRes)
        jniLibs.srcDirs(jniDir)
    }
    signingConfigs {
        if (hasReleaseKey) {
            create("release") {
                storeFile = file(keystoreProps.getProperty("storeFile"))
                storePassword = keystoreProps.getProperty("storePassword")
                keyAlias = keystoreProps.getProperty("keyAlias")
                keyPassword = keystoreProps.getProperty("keyPassword")
            }
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName(if (hasReleaseKey) "release" else "debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging {
        jniLibs.keepDebugSymbols += "**/libloser.so"
        jniLibs.useLegacyPackaging = true
    }
    lint {
        checkReleaseBuilds = false
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    // Google's barcode scanner UI (Play services: no camera permission, nothing bundled).
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
    // FileProvider (camera output, CSV share) and EXIF rotation of label photos.
    implementation("androidx.core:core:1.13.1")
    implementation("androidx.exifinterface:exifinterface:1.3.7")
    // Steps (read-only, the day's total).
    implementation("androidx.health.connect:connect-client:1.1.0")
}

val copyIcon by tasks.registering(Copy::class) {
    from(rootProject.file("../assets/icon.png")) { rename { "ic_launcher.png" } }
    into(iconRes.map { it.dir("mipmap-xxxhdpi") })
}
tasks.named("preBuild") { dependsOn(copyIcon) }
