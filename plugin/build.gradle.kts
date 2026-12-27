import java.security.MessageDigest

plugins {
    java
}

version = "1.0.0"

repositories {
    mavenCentral()
    maven("https://repo.papermc.io/repository/maven-public/")
}

// The oldest server the plugin supports, at one exact build. Only its signatures
// are used and nothing of it is packaged, but it must not change under us.
val paperApi = "io.papermc.paper:paper-api:1.21.4-R0.1-20250925.065901-231"
val paperApiSha256 = "3feb8489c6a603f5b7bb9f623cf67dae42b893827f8b5fedb2c2b69648c168a0"

dependencies {
    compileOnly(paperApi)
    // The server brings Gson; tests need the same one.
    testImplementation("com.google.code.gson:gson:2.11.0")
    testImplementation(platform("org.junit:junit-bom:5.11.4"))
    testImplementation("org.junit.jupiter:junit-jupiter")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

java {
    toolchain.languageVersion = JavaLanguageVersion.of(21)
}

tasks.withType<JavaCompile>().configureEach {
    options.encoding = "UTF-8"
    options.compilerArgs.addAll(listOf("-Xlint:all,-processing,-serial", "-Werror"))
}

tasks.compileJava {
    val api = configurations.compileClasspath.map { it.filter { file -> file.name.startsWith("paper-api-") } }
    val expected = paperApiSha256
    doFirst {
        val bytes = api.get().singleFile.readBytes()
        val found = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
        check(found == expected) { "paper-api is not the expected file: $found" }
    }
}

tasks.processResources {
    val version = project.version.toString()
    inputs.property("version", version)
    filesMatching("plugin.yml") { expand("version" to version) }
}

tasks.test {
    useJUnitPlatform()
    testLogging { events("failed"); exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL }
}

tasks.jar {
    archiveVersion = ""
    // The same sources give the same bytes.
    isPreserveFileTimestamps = false
    isReproducibleFileOrder = true
}

// For crates/e2e/tests/admin_link.rs: how to start the protocol without Minecraft.
tasks.register("stub") {
    dependsOn(tasks.testClasses)
    val classpath = sourceSets.test.get().runtimeClasspath
    val file = layout.buildDirectory.file("stub.classpath")
    inputs.files(classpath)
    outputs.file(file)
    doLast { file.get().asFile.writeText(classpath.asPath) }
}

// The engine embeds this copy with include_bytes!.
tasks.register<Copy>("publishToEngine") {
    from(tasks.jar)
    into(layout.projectDirectory.dir("packaged"))
}
