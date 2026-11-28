# GitDesk

GitDesk is a native desktop Git client for a developer working with GitHub repositories. The main workflows are reviewing and committing changes, reading commit history, and switching branches and syncing with a remote.

## Platform

Rust with Zed Industries’ GPUI. Repository operations use the installed Git executable and its credential helper. The app opens working trees on disk and shows the result of each operation. The target platforms are Windows, macOS, and Linux on x86-64 and ARM64. Appearance supports Light, Dark, and System Default.
