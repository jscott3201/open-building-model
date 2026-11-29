//! `.github/workflows/ci.yml` as it must be, all of it but its `name`. The
//! workflow test compares the parsed file with this, so a change to what CI
//! runs, or with which tools and settings, is a change to this file in the
//! same pull request, where review sees it. Comments are left out; YAML
//! ignores them.

/// The pinned `ci.yml`.
pub const WORKFLOW: &str = r##"name: CI
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read
concurrency:
  group: ci-${{ github.event.pull_request.number || github.sha }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
env:
  CARGO_TERM_COLOR: always
  CARGO_INCREMENTAL: "0"
  NEXTEST_VERSION: "0.9.152"
  CARGO_DENY_VERSION: "0.20.2"
jobs:
  gate:
    name: gate
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Check the files that choose cargo
        shell: bash
        run: |
          set -euo pipefail
          fail() { echo "::error::$*"; exit 1; }
          sha256sum --check --strict - <<'DIGESTS' || fail "rust-toolchain.toml or .cargo/config.toml is not the pinned file"
          9f98bb638d9c5aa0a1210bbace2aa2c36365d5526313101200f4108468458bf2  rust-toolchain.toml
          6d31720e62a2f466fda8fe5a9b7f2ffbeee0bf5906fb86e793c99f369088029c  .cargo/config.toml
          DIGESTS
          found=$(find . -path ./.git -prune -o \( -iname rust-toolchain -o -iname rust-toolchain.toml -o -ipath '*/.cargo/config' -o -ipath '*/.cargo/config.toml' \) -print | LC_ALL=C sort)
          test "$found" = "$(printf './.cargo/config.toml\n./rust-toolchain.toml')" || fail "unexpected toolchain or cargo config files: $found"
          dir=$(dirname "$PWD")
          while true; do
            for name in rust-toolchain rust-toolchain.toml .cargo/config .cargo/config.toml; do
              test ! -e "$dir/$name" || fail "$dir/$name would be read by rustup or cargo"
            done
            if [ "$dir" = / ]; then break; fi
            dir=$(dirname "$dir")
          done
          for name in config config.toml; do
            test ! -e "${CARGO_HOME:-$HOME/.cargo}/$name" || fail "a cargo config in CARGO_HOME would be read"
          done
          echo "the toolchain file and cargo config are the pinned ones"
      - name: Install the pinned toolchain
        run: rustup toolchain install
      - uses: actions/setup-python@6d4fd22b20465ccc0f7354476588e8df7c9ca0e0 # v7.1.0
        with:
          python-version: "3.15.2"
      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
        with:
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - uses: taiki-e/install-action@073e1fd0bc889c9aee68dbaaa927cde1b5653a83 # v2.90.11
        with:
          tool: cargo-nextest@${{ env.NEXTEST_VERSION }},cargo-deny@${{ env.CARGO_DENY_VERSION }}
          fallback: none
      - name: Gate
        shell: bash
        run: |
          set -euo pipefail
          cargo xtask gate --profile ci 2>&1 | tee "$RUNNER_TEMP/gate.log"
          test "$(tail -n 1 "$RUNNER_TEMP/gate.log")" = "gate: all 12 step(s) passed: fmt, clippy, nextest, doctest, deny, check-repo, lints, lint-allows, cargo-config, tool-config, file-size, vectors"
      - name: Upload the test report
        if: ${{ !cancelled() }}
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: junit-x86_64
          path: target/nextest/ci/junit.xml
          if-no-files-found: warn
          retention-days: 14
  test-arm64:
    name: test-arm64
    runs-on: ubuntu-24.04-arm
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Check the files that choose cargo
        shell: bash
        run: |
          set -euo pipefail
          fail() { echo "::error::$*"; exit 1; }
          sha256sum --check --strict - <<'DIGESTS' || fail "rust-toolchain.toml or .cargo/config.toml is not the pinned file"
          9f98bb638d9c5aa0a1210bbace2aa2c36365d5526313101200f4108468458bf2  rust-toolchain.toml
          6d31720e62a2f466fda8fe5a9b7f2ffbeee0bf5906fb86e793c99f369088029c  .cargo/config.toml
          DIGESTS
          found=$(find . -path ./.git -prune -o \( -iname rust-toolchain -o -iname rust-toolchain.toml -o -ipath '*/.cargo/config' -o -ipath '*/.cargo/config.toml' \) -print | LC_ALL=C sort)
          test "$found" = "$(printf './.cargo/config.toml\n./rust-toolchain.toml')" || fail "unexpected toolchain or cargo config files: $found"
          dir=$(dirname "$PWD")
          while true; do
            for name in rust-toolchain rust-toolchain.toml .cargo/config .cargo/config.toml; do
              test ! -e "$dir/$name" || fail "$dir/$name would be read by rustup or cargo"
            done
            if [ "$dir" = / ]; then break; fi
            dir=$(dirname "$dir")
          done
          for name in config config.toml; do
            test ! -e "${CARGO_HOME:-$HOME/.cargo}/$name" || fail "a cargo config in CARGO_HOME would be read"
          done
          echo "the toolchain file and cargo config are the pinned ones"
      - name: Install the pinned toolchain
        run: rustup toolchain install
      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
        with:
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - uses: taiki-e/install-action@073e1fd0bc889c9aee68dbaaa927cde1b5653a83 # v2.90.11
        with:
          tool: cargo-nextest@${{ env.NEXTEST_VERSION }}
          fallback: none
      - name: Tests
        shell: bash
        run: |
          set -euo pipefail
          cargo xtask check nextest --profile ci 2>&1 | tee "$RUNNER_TEMP/nextest.log"
          test "$(tail -n 1 "$RUNNER_TEMP/nextest.log")" = "gate: all 1 step(s) passed: nextest"
      - name: Doctests
        shell: bash
        run: |
          set -euo pipefail
          cargo xtask check doctest 2>&1 | tee "$RUNNER_TEMP/doctest.log"
          test "$(tail -n 1 "$RUNNER_TEMP/doctest.log")" = "gate: all 1 step(s) passed: doctest"
      - name: Upload the test report
        if: ${{ !cancelled() }}
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: junit-arm64
          path: target/nextest/ci/junit.xml
          if-no-files-found: warn
          retention-days: 14
  msrv:
    name: msrv
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    env:
      MSRV: "1.98"
      RUSTUP_TOOLCHAIN: "1.98"
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Check the files that choose cargo
        shell: bash
        run: |
          set -euo pipefail
          fail() { echo "::error::$*"; exit 1; }
          sha256sum --check --strict - <<'DIGESTS' || fail "rust-toolchain.toml or .cargo/config.toml is not the pinned file"
          9f98bb638d9c5aa0a1210bbace2aa2c36365d5526313101200f4108468458bf2  rust-toolchain.toml
          6d31720e62a2f466fda8fe5a9b7f2ffbeee0bf5906fb86e793c99f369088029c  .cargo/config.toml
          DIGESTS
          found=$(find . -path ./.git -prune -o \( -iname rust-toolchain -o -iname rust-toolchain.toml -o -ipath '*/.cargo/config' -o -ipath '*/.cargo/config.toml' \) -print | LC_ALL=C sort)
          test "$found" = "$(printf './.cargo/config.toml\n./rust-toolchain.toml')" || fail "unexpected toolchain or cargo config files: $found"
          dir=$(dirname "$PWD")
          while true; do
            for name in rust-toolchain rust-toolchain.toml .cargo/config .cargo/config.toml; do
              test ! -e "$dir/$name" || fail "$dir/$name would be read by rustup or cargo"
            done
            if [ "$dir" = / ]; then break; fi
            dir=$(dirname "$dir")
          done
          for name in config config.toml; do
            test ! -e "${CARGO_HOME:-$HOME/.cargo}/$name" || fail "a cargo config in CARGO_HOME would be read"
          done
          echo "the toolchain file and cargo config are the pinned ones"
      - name: The MSRV here is the one in Cargo.toml
        run: grep -qx "rust-version = \"$MSRV\"" Cargo.toml
      - name: Install the MSRV toolchain
        run: rustup toolchain install "$MSRV" --profile minimal
      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
        with:
          key: msrv
          save-if: ${{ github.ref == 'refs/heads/main' }}
      - name: Build on the MSRV
        run: cargo "+$MSRV" build --workspace --locked
      - name: Build the tests on the MSRV
        run: cargo "+$MSRV" test --workspace --no-run --locked
  ci-ok:
    name: CI OK
    if: ${{ always() }}
    needs: [gate, test-arm64, msrv]
    runs-on: ubuntu-24.04
    timeout-minutes: 5
    steps:
      - name: Every job passed
        shell: bash
        env:
          RESULTS: ${{ join(needs.*.result, ' ') }}
        run: |
          echo "job results: $RESULTS"
          [ -n "$RESULTS" ] || exit 1
          for result in $RESULTS; do
            [ "$result" = "success" ] || exit 1
          done
"##;
