import java.io.File
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

fun loadProps(file: File): Properties = Properties().apply {
    if (file.exists()) file.inputStream().use { load(it) }
}

// 签名配置按优先级读取：环境变量(CI) > 项目 local.properties > 本机持久目录 ~/.gleam/signing.properties
// 把密钥放在 ~/.gleam/ 下：既永不进公开 Git 仓库，每次解压新版源码也自动复用同一把签名，彻底告别卸载重装。
val localProps = loadProps(rootProject.file("local.properties"))
val userHomeProps = loadProps(File(System.getProperty("user.home"), ".gleam/signing.properties"))

fun secretProp(name: String): String? =
    System.getenv(name)?.takeIf { it.isNotBlank() }
        ?: localProps.getProperty(name)?.takeIf { it.isNotBlank() }
        ?: userHomeProps.getProperty(name)?.takeIf { it.isNotBlank() }
        ?: providers.gradleProperty(name).orNull?.takeIf { it.isNotBlank() }

val releaseStoreFile = secretProp("GLEAM_STORE_FILE")
val releaseStorePassword = secretProp("GLEAM_STORE_PASSWORD")
val releaseKeyAlias = secretProp("GLEAM_KEY_ALIAS")
val releaseKeyPassword = secretProp("GLEAM_KEY_PASSWORD")
val resolvedStoreFile = releaseStoreFile?.let { p ->
    val f = File(p)
    if (f.isAbsolute) f else rootProject.file(p)
}
val hasReleaseSigning = resolvedStoreFile != null &&
    resolvedStoreFile.exists() &&
    !releaseStorePassword.isNullOrBlank() &&
    !releaseKeyAlias.isNullOrBlank() &&
    !releaseKeyPassword.isNullOrBlank()

android {
    namespace = "com.gleamstudio.app"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.gleamstudio.app"
        minSdk = 29
        targetSdk = 35
        versionCode = 212
        versionName = "V2.1.0"

        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = resolvedStoreFile
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
                enableV1Signing = true
                enableV2Signing = true
            }
        }
    }

    // 统一 debug 与 release 签名证书：
    // - 已配置正式密钥（~/.gleam/signing.properties 等）时，debug 与 release 均使用同一把正式密钥，直接覆盖安装不冲突；
    // - 未配置时，两者均统一使用本机固定 ~/.android/debug.keystore，同样可直接覆盖安装无需卸载。
    val unifiedSigning = if (hasReleaseSigning) {
        signingConfigs.getByName("release")
    } else {
        signingConfigs.getByName("debug")
    }

    buildTypes {
        debug {
            signingConfig = unifiedSigning
        }
        release {
            signingConfig = unifiedSigning
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    buildFeatures {
        compose = true
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
}
