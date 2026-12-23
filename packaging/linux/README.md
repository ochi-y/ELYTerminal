# Linux packages

The Linux release uses one x86_64 binary for the tarball, DEB, AppImage and RPM.
The Docker builder uses Ubuntu 22.04 and Rust 1.100.1, the toolchain pinned by
`rust-toolchain.toml`. The build baseline is glibc 2.35; a package does not make
a newer binary compatible with an older glibc.

## Build

With Docker running, from the repository root:

```sh
scripts/linux-packages.sh
```

The scripts forward the standard HTTP(S) proxy variables to Docker. If a local
proxy listens only on loopback, Linux users can run
`LINUX_DOCKER_NETWORK=host scripts/linux-packages.sh`; the default is Docker's
bridge network. Cargo downloads and compilation are cached under
`target/linux-cargo` and `target/linux-build`. `CARGO_BUILD_JOBS` sets the job
count, which defaults to two to limit memory use.

This builds the release binary once and writes these files to `target/release`,
where `VERSION` is read from Cargo's package metadata:

| Format | File |
| --- | --- |
| tar.gz | `ELYTerminal-VERSION-linux-x86_64.tar.gz` |
| DEB | `elyterminal_VERSION_amd64.deb` |
| AppImage | `ELYTerminal-VERSION-linux-x86_64.AppImage` |
| RPM | `elyterminal-VERSION-1.x86_64.rpm` |

The aggregate script also writes `ELYTerminal-VERSION-linux-x86_64.sha256`.
Run `sha256sum -c ELYTerminal-VERSION-linux-x86_64.sha256` from that directory
to verify all four packages. The workflow selects this version's exact filenames,
so packages left from an older build are not selected or uploaded.

The individual `scripts/linux-tar.sh`, `scripts/linux-deb.sh`,
`scripts/linux-appimage.sh` and `scripts/linux-rpm.sh` also build and package
their format through Docker. The tar script retains native ARM64 builds and
their original host architecture suffix; these need validation on ARM hardware.
The new formats and aggregate script require x86_64.

To skip compilation, pass `LINUX_BINARY` in a prepared build environment and
choose the output directory with `LINUX_OUT_DIR`. Native tools are required;
the AppImage bundler uses Ubuntu's library paths and license records:

```sh
docker run --rm --user "$(id -u):$(id -g)" \
  -v "$PWD:/src" -w /src \
  -e LINUX_BINARY=/src/target/release/elyterminal \
  -e LINUX_OUT_DIR=/src/target/release \
  elyterminal-release scripts/linux-deb.sh
```

Native packages install the binary in `/usr/bin`, the shared desktop entry in
`/usr/share/applications`, and the existing SVG under the hicolor icon theme.
ELF dependency scans supply native library requirements. Libraries loaded at
runtime and external programs need explicit requirements as well: Git uses
`git` and desktop links use `xdg-open`.
Native package copies are stripped; the tarball keeps the original binary.
RPM builds use an isolated temporary database, so an unprivileged builder
does not need a user or system RPM database.
`man elyterminal` describes startup and the settings location.

The release binary statically links FreeType. `freetype-sys` builds its bundled
copy when `pkg-config` finds FreeType below 24.3.18, as Ubuntu 22.04 does, and
that distribution is the glibc 2.35 build baseline. The FreeType license ships
as `/usr/share/doc/elyterminal/FreeType-LICENSE.txt`; the DEB's lintian override
records why the library is embedded, and the RPM's `License` names FTL.

The AppImage keeps its own AppDir. Its packaging tool and runtime have fixed
official download URLs and SHA-256 checks. Host glibc, graphics drivers and
desktop integration libraries stay on the host; an AppImage is not a static
binary.

## Compound text decoder

`vendor/xim-ctext` is ELYTerminal's own compound text decoder under xim-ctext's
name, which reads every set libX11 writes through libX11's own tables. Why it
stands and when it goes are in `vendor/xim-ctext/README.md`; libX11's notice
for the tables ships in all four formats as `libX11-lcUniConv`.

## CI and releases

CI also runs `lintian --fail-on error` on the DEB; the one embedded-library
override is checked into `packaging/linux/elyterminal.lintian-overrides`.

`.github/workflows/linux-packages.yml` builds all formats on pull requests, branch pushes, and manual dispatch. Cargo downloads,
release compilation and verified AppImage tools are cached between runs.
It has read-only
repository permission, uses no secrets and uploads workflow artifacts for
review. Downloaded AppImages may need `chmod +x` after artifact extraction.

The existing release workflow keeps its macOS signing job. Linux package
publication remains a maintainer action: build the packages for the release's
commit, inspect their checksums, then use the existing helper
for each file on the already-created release:

```sh
scripts/release-asset.sh target/release/elyterminal_VERSION_amd64.deb
scripts/release-asset.sh target/release/ELYTerminal-VERSION-linux-x86_64.AppImage
scripts/release-asset.sh target/release/elyterminal-VERSION-1.x86_64.rpm
```

The helper replaces an asset with the same name and uploads its stable,
versionless alias for the website. `--alias-only FILE` uploads only that alias.
Check the version and target release before running it. The tarball remains part
of the same release; no packaging workflow creates or publishes a release
automatically.
