import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// Číslo dává jen GitHub. Místní sestavení ho nemá a samo se neaktualizuje.
val number = providers.environmentVariable("LISTEK_CISLO").orNull?.toInt()

android {
    namespace = "cz.listek"
    compileSdk = 36

    defaultConfig {
        applicationId = "cz.listek"
        minSdk = 26
        targetSdk = 36
        versionCode = number ?: 1
        versionName = "1.0.${number ?: 1}"
    }

    // Podpis je z klíče tohohle počítače, aplikace nejde přes žádný obchod. Vydání na GitHubu
    // podepisuje stejným klíčem až android.yml.
    // Novější verze jde nainstalovat přes starší, jen když je podepsaná stejně.
    buildTypes {
        release {
            buildConfigField("boolean", "Z_GITHUBU", "${number != null}")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.getByName("debug")
        }
        debug {
            buildConfigField("boolean", "Z_GITHUBU", "false")
            applicationIdSuffix = ".zkouska"
        }
    }

    buildFeatures {
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    androidResources {
        localeFilters += "cs"
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
        allWarningsAsErrors = true
    }
}

dependencies {
    implementation("androidx.core:core:1.17.0")
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20180813")
}
