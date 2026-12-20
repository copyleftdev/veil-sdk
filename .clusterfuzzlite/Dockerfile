FROM gcr.io/oss-fuzz-base/base-builder-rust@sha256:b88dc4e013749c3b0470b3bce850e3b5ad73c196696461c980c067e1b9a2a6d0
WORKDIR $SRC/veil
COPY sdk/Cargo.toml sdk/Cargo.lock sdk/
COPY sdk/crates/ sdk/crates/
COPY fuzz/Cargo.toml fuzz/Cargo.lock fuzz/
COPY fuzz/fuzz_targets/ fuzz/fuzz_targets/
COPY fuzz/seeds/ fuzz/seeds/
COPY .clusterfuzzlite/build.sh $SRC/build.sh
RUN cargo fetch --manifest-path fuzz/Cargo.toml --locked
