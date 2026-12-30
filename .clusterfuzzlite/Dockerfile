FROM gcr.io/oss-fuzz-base/base-builder-rust@sha256:503035e2840f0e084684762b6b1ba4e5bde4a9999f2246ce9d4772f670812ea2
WORKDIR $SRC/veil
COPY sdk/Cargo.toml sdk/Cargo.lock sdk/
COPY sdk/crates/ sdk/crates/
COPY fuzz/Cargo.toml fuzz/Cargo.lock fuzz/
COPY fuzz/fuzz_targets/ fuzz/fuzz_targets/
COPY fuzz/seeds/ fuzz/seeds/
COPY .clusterfuzzlite/build.sh $SRC/build.sh
RUN cargo fetch --manifest-path fuzz/Cargo.toml --locked
