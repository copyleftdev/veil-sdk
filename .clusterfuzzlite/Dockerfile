FROM gcr.io/oss-fuzz-base/base-builder-rust@sha256:6dcc9747714999670c3e4d03fdbd598f39161f6a3dc7424d694e1ea8c097d8f2
WORKDIR $SRC/veil
COPY sdk/Cargo.toml sdk/Cargo.lock sdk/
COPY sdk/crates/ sdk/crates/
COPY fuzz/Cargo.toml fuzz/Cargo.lock fuzz/
COPY fuzz/fuzz_targets/ fuzz/fuzz_targets/
COPY fuzz/seeds/ fuzz/seeds/
COPY .clusterfuzzlite/build.sh $SRC/build.sh
RUN cargo fetch --manifest-path fuzz/Cargo.toml --locked
