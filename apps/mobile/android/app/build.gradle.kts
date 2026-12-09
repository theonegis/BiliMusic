plugins {
    id("com.android.application")
    id("dev.flutter.flutter-gradle-plugin")
}

android {
    namespace = "cn.tzy.bilimusic"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "cn.tzy.bilimusic"
        minSdk = 24
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        externalNativeBuild {
            cmake {
                arguments += "-DBILIMUSIC_RUST_TARGET_DIR=${layout.buildDirectory.dir("bilimusic-rust").get().asFile}"
            }
        }
        targetSdk = 36
        // Uses the version code from pubspec.yaml. When using split APKs, 1000 * ABI_VERSION
        // is added automatically by Flutter. (https://developer.android.com/studio/build/configure-apk-splits#configure-APK-versions)
        // You can force using the value of versionCode by specifying the `-P force-version-code-ignoring-abi=true`
        // flag during build.
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/CMakeLists.txt")
            version = "3.22.1"
        }
    }

}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}


dependencies {
    implementation("androidx.media3:media3-exoplayer:1.9.2")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
}

val buildBiliMusicRust by tasks.registering(Exec::class) {
    val sdk = androidComponents.sdkComponents.sdkDirectory.get().asFile
    val ndk = sdk.resolve("ndk/${android.ndkVersion}")
    val rustTarget = layout.buildDirectory.dir("bilimusic-rust").get().asFile
    workingDir(rootProject.projectDir.parentFile)
    commandLine("bash", "scripts/build-android.sh", ndk, rustTarget)
}

tasks.configureEach {
    if (name.startsWith("configureCMake") || name == "preBuild") dependsOn(buildBiliMusicRust)
}
