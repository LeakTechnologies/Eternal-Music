plugins {
  alias(libs.plugins.android.application)
  alias(libs.plugins.compose.compiler)
  alias(libs.plugins.kotlin.serialization)
}

val repoRoot = rootProject.projectDir.parentFile
fun buildConfigString(value: String): String =
  "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"") + "\""
val updateManifestUrl = providers.gradleProperty("eternal.updateManifestUrl")
  .orElse(providers.environmentVariable("ETERNAL_UPDATE_MANIFEST_URL"))
  .orElse("https://github.com/LeakTechnologies/Eternal-Music/releases/latest/download/eternal.json")
val updatePublicKeyHex = providers.gradleProperty("eternal.updatePublicKey")
  .orElse(providers.environmentVariable("ETERNAL_UPDATE_PUBLIC_KEY"))
  .orElse("")
val releaseKeystorePath = providers.environmentVariable("ETERNAL_ANDROID_KEYSTORE_PATH")
  .orNull?.takeIf { it.isNotBlank() }
val bundledLicenseAssets = layout.buildDirectory.dir("generated/bundledLicenseAssets")
val syncBundledLicenses = tasks.register<Sync>("syncBundledLicenses") {
  into(bundledLicenseAssets.map { it.dir("licenses") })
  from(File(repoRoot, "LICENSE"))
  from(File(repoRoot, "THIRD_PARTY_NOTICES.md"))
  from(File(repoRoot, "TRADEMARKS.md"))
  from(File(repoRoot, "assets/themes")) {
    include("CATPPUCCIN-NOTICE.txt", "ITERM2-LICENSE.txt", "PROVENANCE.md")
  }
}

android {
  sourceSets.getByName("main").assets.srcDir(bundledLicenseAssets.get().asFile)
  namespace = "com.leaktechnologies.eternal"
  compileSdk = 36
  defaultConfig {
    applicationId = "com.leaktechnologies.eternal"
    minSdk = 26
    targetSdk = 36
    versionCode = 304
    versionName = "0.1.303"
    buildConfigField("String", "UPDATE_MANIFEST_URL", buildConfigString(updateManifestUrl.get()))
    buildConfigField("String", "UPDATE_PUBLIC_KEY_HEX", buildConfigString(updatePublicKeyHex.get()))
  }

  signingConfigs {
    if (releaseKeystorePath != null) {
      create("release") {
        storeFile = file(releaseKeystorePath)
        storePassword = providers.environmentVariable("ETERNAL_ANDROID_KEYSTORE_PASSWORD").orNull
        keyAlias = providers.environmentVariable("ETERNAL_ANDROID_KEY_ALIAS").orNull
        keyPassword = providers.environmentVariable("ETERNAL_ANDROID_KEY_PASSWORD").orNull
      }
    }
  }

  buildTypes {
    release {
      isMinifyEnabled = false
      if (releaseKeystorePath == null &&
        gradle.startParameter.taskNames.any { it.contains("Release", ignoreCase = true) }
      ) {
        throw GradleException(
          "Release signing requires ETERNAL_ANDROID_KEYSTORE_PATH, " +
            "ETERNAL_ANDROID_KEYSTORE_PASSWORD, ETERNAL_ANDROID_KEY_ALIAS and " +
            "ETERNAL_ANDROID_KEY_PASSWORD."
        )
      }
      signingConfig = signingConfigs.findByName("release")
      proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
    }
  }
  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
  }
  buildFeatures {
    compose = true
    aidl = false
    buildConfig = true
    shaders = false
  }

  packaging {
    resources {
      // Keep upstream licence files in the APK when dependency archives
      // contain duplicate copies of the same licence text.
      pickFirsts += "/META-INF/{AL2.0,LGPL2.1}"
    }
  }
}

tasks.named("preBuild") {
  dependsOn(syncBundledLicenses)
}
tasks.matching { it.name.startsWith("merge") && it.name.endsWith("Assets") }.configureEach {
  dependsOn(syncBundledLicenses)
}

kotlin {
  jvmToolchain(17)
}

dependencies {
  val composeBom = platform(libs.androidx.compose.bom)
  implementation(composeBom)
  androidTestImplementation(composeBom)

  // Core Android dependencies
  implementation(libs.androidx.core.ktx)
  implementation(libs.androidx.car.app)
  implementation(libs.androidx.media)
  implementation(libs.androidx.lifecycle.runtime.ktx)
  implementation(libs.androidx.activity.compose)

  // Arch Components
  implementation(libs.androidx.lifecycle.runtime.compose)
  implementation(libs.androidx.lifecycle.viewmodel.compose)

  // Compose
  implementation(libs.androidx.compose.ui)
  implementation(libs.androidx.compose.ui.tooling.preview)
  implementation(libs.androidx.compose.material3)
  implementation(libs.androidx.palette)
  implementation(libs.androidx.compose.material.icons.extended)
  // Tooling
  debugImplementation(libs.androidx.compose.ui.tooling)
  // Instrumented tests
  androidTestImplementation(libs.androidx.compose.ui.test.junit4)
  debugImplementation(libs.androidx.compose.ui.test.manifest)

  // Local tests: jUnit, coroutines, Android runner
  testImplementation(libs.junit)
  testImplementation(libs.kotlinx.coroutines.test)

  // Instrumented tests: jUnit rules and runners
  androidTestImplementation(libs.androidx.test.core)
  androidTestImplementation(libs.androidx.test.ext.junit)
  androidTestImplementation(libs.androidx.test.runner)
  androidTestImplementation(libs.androidx.test.espresso.core)

  // Sync client and playback
  implementation(libs.okhttp)
  implementation(libs.kotlinx.serialization.json)
  implementation(libs.androidx.media3.exoplayer)
  implementation(libs.androidx.media3.datasource.okhttp)
  implementation(libs.androidx.media3.ui)
  implementation(libs.androidx.media3.session)
  implementation(libs.play.services.wearable)
  // Navigation
  implementation(libs.androidx.navigation3.ui)
  implementation(libs.androidx.navigation3.runtime)
  implementation(libs.androidx.lifecycle.viewmodel.navigation3)
}















