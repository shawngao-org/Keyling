// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "Keyling",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .executable(name: "Keyling", targets: ["Keyling"])
    ],
    targets: [
        .target(
            name: "CLlimeCore",
            path: "Sources/CLlimeCore",
            publicHeadersPath: "include"
        ),
        .executableTarget(
            name: "Keyling",
            dependencies: ["CLlimeCore"],
            path: "Sources/Keyling",
            linkerSettings: [
                .unsafeFlags(["-L../target/release"]),
                .linkedLibrary("llime_ffi"),
                .linkedLibrary("iconv"),
                .linkedLibrary("resolv"),
                .linkedLibrary("z"),
                .linkedFramework("InputMethodKit"),
                .linkedFramework("Cocoa"),
                .linkedFramework("SwiftUI"),
                .linkedFramework("Carbon"),
                .linkedFramework("JavaScriptCore"),
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
                .unsafeFlags(["-Xlinker", "-weak_framework", "-Xlinker", "Translation"]),
            ]
        )
    ]
)
