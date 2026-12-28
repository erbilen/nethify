# Nethify Windows builds

The [release workflow](.github/workflows/release.yml) builds unsigned portable and setup executables from the ana branch. Each [release](https://github.com/erbilen/nethify/releases) includes SHA256SUMS.txt. Compare its values with the output of Get-FileHash before installing. Checksums verify file integrity and do not provide a publisher signature.
