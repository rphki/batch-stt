#!/bin/zsh
# Builds the program and puts MLX's kernel file beside it, where MLX looks first.
set -eu
cd "${0:A:h}/.."
cargo build --release
cp target/metallib/mlx.metallib target/release/
