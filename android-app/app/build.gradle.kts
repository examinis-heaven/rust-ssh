plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.rustssh.app"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.rustssh.app"
        minSdk = 24
        targetSdk = 35
        versionCode = 24
        versionName = "0.2.4"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    // Critical for Android 10-15+: extracts librust_sshd.so into nativeLibraryDir with SELinux exec permission
    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
}
